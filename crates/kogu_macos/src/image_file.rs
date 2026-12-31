//! Images that macOS can read, such as HEIC and AVIF.

use std::fmt;

use objc2::rc::autoreleasepool;
use objc2_core_foundation::{
    CFData, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize,
};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGColorSpaceModel, CGContext, CGImage, CGImageAlphaInfo,
    kCGColorSpaceSRGB,
};
use objc2_image_io::{
    CGImageSource, CGImageSourceStatus, kCGImagePropertyOrientation, kCGImagePropertyPixelHeight,
    kCGImagePropertyPixelWidth,
};

use crate::{Ending, ending};

/// The bytes of a pixel: red, green, blue, and alpha.
const PIXEL_BYTES: usize = 4;
/// The orientation of an image that needs no rotation.
const UPRIGHT: u8 = 1;

/// The pixels of an image file.
#[derive(Clone, PartialEq, Eq)]
pub struct ImagePixels {
    /// The width in pixels before the rotation.
    pub width: u32,
    /// The height in pixels before the rotation.
    pub height: u32,
    /// The rows from the top to the bottom. Each pixel has the bytes red, green, blue,
    /// and alpha. The colors are not multiplied with the alpha value.
    pub pixels: Vec<u8>,
    /// Whether the file contains alpha values.
    pub has_alpha: bool,
    /// The orientation from 1 to 8, as Exif defines it. The pixels are not rotated.
    pub orientation: u8,
    /// The ICC profile of the colors. `None` means sRGB.
    pub color_profile: Option<Vec<u8>>,
}

impl fmt::Debug for ImagePixels {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ImagePixels")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("has_alpha", &self.has_alpha)
            .field("orientation", &self.orientation)
            .finish_non_exhaustive()
    }
}

/// The reason why macOS returns no pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFailure {
    /// macOS does not know the format.
    Unknown,
    /// The image has more pixels than the limit. The function did not decode it.
    TooLarge {
        /// The width in pixels.
        width: u32,
        /// The height in pixels.
        height: u32,
    },
    /// The file ends too early, so a part of the image is missing.
    CutOff,
    /// The file starts correctly, but macOS cannot decode the image.
    Damaged,
}

/// Returns the number of images in a file, for example the frames of an animation or the
/// pages of a TIFF. An unknown format has no image.
pub fn image_count(content: &[u8]) -> usize {
    autoreleasepool(|_| {
        // SAFETY: The function has no options.
        let source = unsafe { CGImageSource::with_data(&CFData::from_bytes(content), None) };
        // SAFETY: The source is valid.
        source.map_or(0, |source| unsafe { source.count() })
    })
}

/// Decodes the main image of a file. The function works on each thread.
///
/// The colors stay in the color space of the file if 8 bits per color can store them.
/// Other colors, such as CMYK and HDR, become sRGB.
///
/// # Errors
///
/// Returns the reason if the image has more than `greatest_pixels` pixels, or if macOS
/// cannot read it.
pub fn read_image(content: &[u8], greatest_pixels: u64) -> Result<ImagePixels, ImageFailure> {
    autoreleasepool(|_| {
        // SAFETY: The function has no options.
        let source = unsafe { CGImageSource::with_data(&CFData::from_bytes(content), None) }
            .ok_or(ImageFailure::Unknown)?;
        // SAFETY: The source is valid.
        let (count, index) = unsafe { (source.count(), source.primary_image_index()) };
        if count == 0 {
            return Err(ImageFailure::Unknown);
        }
        if ending(content) == Ending::CutOff {
            return Err(ImageFailure::CutOff);
        }
        let properties = Properties::new(&source, index).ok_or(ImageFailure::Damaged)?;
        // SAFETY: The constants exist in all versions of macOS.
        let (width, height, orientation) = unsafe {
            (
                properties.number(kCGImagePropertyPixelWidth),
                properties.number(kCGImagePropertyPixelHeight),
                properties.number(kCGImagePropertyOrientation),
            )
        };
        if let (Some(width), Some(height)) = (width, height) {
            check_size(width, height, greatest_pixels)?;
        }
        // SAFETY: The function has no options.
        let image = unsafe { source.image_at_index(index, None) }.ok_or(ImageFailure::Damaged)?;
        let orientation = orientation
            .and_then(|orientation| u8::try_from(orientation).ok())
            .filter(|orientation| (1..=8).contains(orientation));
        let pixels = draw(&image, orientation.unwrap_or(UPRIGHT), greatest_pixels)?;
        // macOS notices a missing part only while it decodes the pixels.
        // SAFETY: The source is valid.
        match unsafe { source.status_at_index(index) } {
            CGImageSourceStatus::StatusComplete => Ok(pixels),
            _ => Err(ImageFailure::CutOff),
        }
    })
}

/// Returns the ICC profile that describes the colors of the main image. macOS also
/// creates it from a short description, such as the chunk `cICP` of a PNG. Returns
/// `None` if 8 bits per color cannot store the colors, or if macOS cannot read the file.
pub fn color_profile(content: &[u8]) -> Option<Vec<u8>> {
    autoreleasepool(|_| {
        // SAFETY: The function has no options.
        let source = unsafe { CGImageSource::with_data(&CFData::from_bytes(content), None) }?;
        // SAFETY: The source is valid, and the function has no options.
        let image = unsafe { source.image_at_index(source.primary_image_index(), None) }?;
        let space = CGImage::color_space(Some(&image)).filter(|space| fits_into_bytes(space));
        Some(CGColorSpace::icc_data(space.as_deref())?.to_vec())
    })
}

/// The properties of an image that macOS reads without decoding the pixels.
struct Properties(CFRetained<CFDictionary<CFString, CFType>>);

impl Properties {
    fn new(source: &CGImageSource, index: usize) -> Option<Self> {
        // SAFETY: The function has no options.
        let properties = unsafe { source.properties_at_index(index, None) }?;
        // SAFETY: ImageIO documents that all keys are strings. Each value is an object of
        // Core Foundation.
        Some(Self(unsafe { CFRetained::cast_unchecked(properties) }))
    }

    fn number(&self, key: &CFString) -> Option<u32> {
        let value = self.0.get(key)?.downcast::<CFNumber>().ok()?;
        u32::try_from(value.as_i64()?).ok()
    }
}

fn check_size(width: u32, height: u32, greatest_pixels: u64) -> Result<(), ImageFailure> {
    if width == 0 || height == 0 {
        Err(ImageFailure::Damaged)
    } else if u64::from(width) * u64::from(height) > greatest_pixels {
        Err(ImageFailure::TooLarge { width, height })
    } else {
        Ok(())
    }
}

/// Draws the image into memory with a known order of the bytes.
fn draw(
    image: &CGImage,
    orientation: u8,
    greatest_pixels: u64,
) -> Result<ImagePixels, ImageFailure> {
    let (columns, rows) = (CGImage::width(Some(image)), CGImage::height(Some(image)));
    let side = |side| u32::try_from(side).map_err(|_| ImageFailure::Damaged);
    let (width, height) = (side(columns)?, side(rows)?);
    // The properties can be wrong, so the limit also applies to the decoded image.
    check_size(width, height, greatest_pixels)?;

    let own_space = CGImage::color_space(Some(image)).filter(|space| fits_into_bytes(space));
    let own_profile = CGColorSpace::icc_data(own_space.as_deref());
    // SAFETY: The constant exists in all versions of macOS.
    let standard = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }));
    let space = own_space.filter(|_| own_profile.is_some()).or(standard);

    let row_bytes = columns * PIXEL_BYTES;
    let mut pixels = vec![0; row_bytes * rows];
    // SAFETY: The buffer has `rows` rows with `row_bytes` bytes. It lives longer than the
    // context, and nothing else uses it until the end of the context.
    let context = unsafe {
        CGBitmapContextCreate(
            pixels.as_mut_ptr().cast(),
            columns,
            rows,
            8,
            row_bytes,
            space.as_deref(),
            CGImageAlphaInfo::PremultipliedLast.0,
        )
    }
    .ok_or(ImageFailure::Damaged)?;
    let area = CGRect::new(
        CGPoint::new(0., 0.),
        CGSize::new(f64::from(width), f64::from(height)),
    );
    CGContext::draw_image(Some(&context), area, Some(image));
    drop(context);

    let has_alpha = !matches!(
        CGImage::alpha_info(Some(image)),
        CGImageAlphaInfo::None | CGImageAlphaInfo::NoneSkipFirst | CGImageAlphaInfo::NoneSkipLast
    );
    if has_alpha {
        divide_by_alpha(&mut pixels);
    }
    Ok(ImagePixels {
        width,
        height,
        pixels,
        has_alpha,
        orientation,
        color_profile: own_profile.map(|profile| profile.to_vec()),
    })
}

/// Returns whether a context with 8 bits per color can use the color space.
fn fits_into_bytes(space: &CGColorSpace) -> bool {
    CGColorSpace::model(Some(space)) == CGColorSpaceModel::RGB
        && space.supports_output()
        && !space.uses_extended_range()
        && !space.uses_itur_2100_tf()
}

/// Undoes the multiplication of the colors with the alpha values.
fn divide_by_alpha(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<PIXEL_BYTES>().0 {
        let alpha = u16::from(pixel[3]);
        for color in &mut pixel[..3] {
            // An invisible pixel has no color.
            let value = (u16::from(*color) * 255 + alpha / 2).checked_div(alpha);
            *color = u8::try_from(value.unwrap_or(0)).unwrap_or(u8::MAX);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A HEIC of 64 × 48 pixels with the orientation 6 and with colors in Display P3.
    /// ImageIO wrote the file. The quarters are red, green, blue, and white.
    const HEIC: &[u8] = include_bytes!("../../kogu_images/testdata/camera.heic");
    const AVIF: &[u8] = include_bytes!("../../kogu_images/testdata/camera.avif");
    /// A JPEG 2000 of 64 × 48 pixels. `sips -s format jp2` wrote the file.
    const JP2: &[u8] = include_bytes!("../../kogu_images/testdata/picture.jp2");
    const JPEG: &[u8] = include_bytes!("../../kogu_images/testdata/camera.jpg");
    const LIMIT: u64 = 1_000_000;

    fn is_near(pixel: &[u8], expected: [u8; 4]) -> bool {
        let mut pairs = pixel.iter().zip(expected);
        pairs.all(|(value, expected)| value.abs_diff(expected) < 12)
    }

    #[test]
    fn reads_the_pixels_of_a_photo() {
        // An AVIF has a rotation of its own. The one in its Exif data has no effect.
        for (content, orientation) in [(HEIC, 6), (AVIF, 1)] {
            let image = read_image(content, LIMIT).unwrap();
            assert_eq!((image.width, image.height), (64, 48));
            assert_eq!(image.orientation, orientation);
            assert!(!image.has_alpha);
            assert_eq!(image.pixels.len(), 64 * 48 * 4);
            let pixel = |x: usize, y: usize| &image.pixels[(y * 64 + x) * 4..][..4];
            assert!(is_near(pixel(8, 8), [255, 0, 0, 255]), "{:?}", pixel(8, 8));
            assert!(is_near(pixel(56, 8), [0, 255, 0, 255]));
            assert!(is_near(pixel(8, 40), [0, 0, 255, 255]));
            assert!(is_near(pixel(56, 40), [255, 255, 255, 255]));
            // The signature is at byte 36 of each ICC profile.
            let profile = image.color_profile.unwrap();
            assert_eq!(&profile[36..40], b"acsp");
        }
    }

    #[test]
    fn refuses_a_large_image_before_the_decoding() {
        let failure = ImageFailure::TooLarge {
            width: 64,
            height: 48,
        };
        assert_eq!(read_image(HEIC, 64 * 48 - 1), Err(failure));
        assert!(read_image(HEIC, 64 * 48).is_ok());
    }

    #[test]
    fn a_wrong_file_has_a_reason() {
        for content in [&b""[..], b"no picture", &[0; 100]] {
            assert_eq!(read_image(content, LIMIT), Err(ImageFailure::Unknown));
            assert_eq!(image_count(content), 0);
        }
        for length in (20..HEIC.len()).step_by(97) {
            // Each part of the file has an error, and the app does not stop.
            assert!(read_image(&HEIC[..length], LIMIT).is_err(), "{length}");
        }
    }

    #[test]
    fn an_image_without_its_end_has_no_pixels() {
        for content in [JP2, JPEG, HEIC, AVIF] {
            assert!(read_image(content, LIMIT).is_ok());
            for percent in [60, 99] {
                let part = &content[..content.len() * percent / 100];
                assert_eq!(
                    read_image(part, LIMIT),
                    Err(ImageFailure::CutOff),
                    "{percent}"
                );
            }
        }
    }

    #[test]
    fn other_data_after_an_image_has_no_effect() {
        for content in [HEIC, AVIF] {
            let image = read_image(content, LIMIT);
            for end in [&b"\n"[..], &[0; 4], b"a short text"] {
                assert_eq!(
                    read_image(&[content, end].concat(), LIMIT),
                    image,
                    "{end:?}"
                );
            }
        }
    }

    #[test]
    fn a_color_is_not_multiplied_with_its_alpha_value() {
        let mut pixels = vec![100, 50, 0, 128, 9, 9, 9, 0, 1, 2, 3, 255];
        divide_by_alpha(&mut pixels);
        assert_eq!(pixels, [199, 100, 0, 128, 0, 0, 0, 0, 1, 2, 3, 255]);
    }

    #[test]
    fn counts_the_images() {
        assert_eq!(image_count(HEIC), 1);
    }
}
