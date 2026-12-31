//! PNG files with a palette for images with few colors.

use std::{borrow::Cow, collections::HashMap};

use image::{ColorType, DynamicImage, RgbaImage};
use png::{BitDepth, Compression, Encoder, EncodingError, Filter, Info, text_metadata::ITXtChunk};

/// The number of colors that a palette can contain.
const PALETTE_LIMIT: usize = 256;
/// The name of the text with the XMP data. The XMP specification defines it.
const XMP_NAME: &str = "XML:com.adobe.xmp";

/// The information next to the pixels.
#[derive(Clone, Copy, Default)]
pub struct Extras<'a> {
    pub profile: Option<&'a [u8]>,
    pub exif: Option<&'a [u8]>,
    pub xmp: Option<&'a str>,
}

/// Writes an image. The colors have 8 or 16 bits.
///
/// # Errors
///
/// Returns an error if the image is empty.
pub fn write(image: &DynamicImage, extras: Extras<'_>) -> Result<Vec<u8>, EncodingError> {
    let mut info = Info::with_size(image.width(), image.height());
    info.icc_profile = extras.profile.map(Cow::Borrowed);
    info.exif_metadata = extras.exif.map(Cow::Borrowed);
    info.utf8_text = extras
        .xmp
        .map(|xmp| ITXtChunk::new(XMP_NAME, xmp))
        .into_iter()
        .collect();
    let palette = match image {
        DynamicImage::ImageRgb8(_) | DynamicImage::ImageRgba8(_) => Palette::new(&image.to_rgba8()),
        _ => None,
    };
    let samples;
    let mut filter = Filter::Adaptive;
    if let Some(palette) = palette {
        info.color_type = png::ColorType::Indexed;
        info.bit_depth = palette.depth;
        let is_opaque = palette.colors.iter().all(|color| color[3] == u8::MAX);
        let transparency = palette.colors.iter().map(|color| color[3]).collect();
        info.trns = (!is_opaque).then_some(transparency);
        let colors = palette.colors.iter().flat_map(|color| &color[..3]);
        info.palette = Some(colors.copied().collect());
        samples = Cow::Owned(palette.rows);
        // The PNG specification recommends no filter for a palette.
        filter = Filter::NoFilter;
    } else {
        info.color_type = match image.color() {
            ColorType::L8 | ColorType::L16 => png::ColorType::Grayscale,
            ColorType::La8 | ColorType::La16 => png::ColorType::GrayscaleAlpha,
            ColorType::Rgb8 | ColorType::Rgb16 => png::ColorType::Rgb,
            _ => png::ColorType::Rgba,
        };
        let channels = usize::from(image.color().channel_count());
        let has_16_bits = usize::from(image.color().bytes_per_pixel()) == channels * 2;
        info.bit_depth = BitDepth::Eight;
        samples = if has_16_bits {
            info.bit_depth = BitDepth::Sixteen;
            // A PNG stores the higher byte first.
            let pairs = image.as_bytes().as_chunks::<2>().0;
            let pairs = pairs.iter().map(|pair| u16::from_ne_bytes(*pair));
            Cow::Owned(pairs.flat_map(u16::to_be_bytes).collect())
        } else {
            Cow::Borrowed(image.as_bytes())
        };
    }
    let mut file = Vec::new();
    let mut encoder = Encoder::with_info(&mut file, info)?;
    encoder.set_compression(Compression::Balanced);
    encoder.set_filter(filter);
    encoder.write_header()?.write_image_data(&samples)?;
    Ok(file)
}

/// The colors of an image, and the rows with the numbers of the colors.
struct Palette {
    colors: Vec<[u8; 4]>,
    depth: BitDepth,
    rows: Vec<u8>,
}

impl Palette {
    /// Returns `None` if the image has too many colors.
    fn new(image: &RgbaImage) -> Option<Self> {
        let mut numbers = HashMap::new();
        let mut colors = Vec::new();
        let mut last = None;
        let mut pixels = Vec::with_capacity(image.len() / 4);
        for pixel in image.pixels() {
            // Equal pixels are usually next to each other.
            let number = match last {
                Some((color, number)) if color == pixel.0 => number,
                _ => *numbers.entry(pixel.0).or_insert_with(|| {
                    colors.push(pixel.0);
                    colors.len() - 1
                }),
            };
            if colors.len() > PALETTE_LIMIT {
                return None;
            }
            last = Some((pixel.0, number));
            pixels.push(u8::try_from(number).unwrap_or(u8::MAX));
        }
        let depth = match colors.len() {
            0..=2 => BitDepth::One,
            3..=4 => BitDepth::Two,
            5..=16 => BitDepth::Four,
            _ => BitDepth::Eight,
        };
        let bits = depth as usize;
        let width = usize::try_from(image.width()).ok()?;
        let rows = pixels.chunks(width.max(1)).flat_map(|row| {
            row.chunks(8 / bits).map(move |part| {
                let packed = part
                    .iter()
                    .fold(0, |byte, number| byte << bits | u16::from(*number));
                // The first pixel of a byte uses the highest bits.
                let missing = (8 / bits - part.len()) * bits;
                u8::try_from(packed << missing & 0xff).unwrap_or_default()
            })
        });
        Some(Self {
            depth,
            rows: rows.collect(),
            colors,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgb, Rgba};

    /// The PNG decoder of macOS reads the file, so the test does not depend on the crate
    /// that wrote it.
    fn read(file: &[u8]) -> RgbaImage {
        let pixels = kogu_macos::read_image(file, 1_000_000).unwrap();
        RgbaImage::from_raw(pixels.width, pixels.height, pixels.pixels).unwrap()
    }

    fn header(file: &[u8]) -> (u8, u8) {
        // The first chunk contains the depth and the type of the colors.
        (file[24], file[25])
    }

    #[test]
    fn few_colors_use_a_palette() {
        for (colors, depth) in [
            (1, 1),
            (2, 1),
            (3, 2),
            (4, 2),
            (5, 4),
            (16, 4),
            (17, 8),
            (256, 8),
        ] {
            let image = RgbaImage::from_fn(23, 13, |x, y| {
                let number = (y * 23 + x) % colors;
                Rgba([number as u8, 10, 20, 255])
            });
            let file = write(&image.clone().into(), Extras::default()).unwrap();
            assert_eq!(header(&file), (depth, 3), "{colors} colors");
            assert_eq!(read(&file), image, "{colors} colors");
        }
    }

    #[test]
    fn a_palette_contains_transparent_colors() {
        let image = RgbaImage::from_fn(5, 5, |x, _| Rgba([200, 100, 0, (x * 60) as u8]));
        let file = write(&image.into(), Extras::default()).unwrap();
        assert_eq!(header(&file).1, 3);
        let read = image::load_from_memory(&file).unwrap().into_rgba8();
        assert_eq!(read[(0, 0)].0[3], 0);
        assert_eq!(read[(2, 4)].0, [200, 100, 0, 120]);
    }

    #[test]
    fn many_colors_and_deep_colors_have_no_palette() {
        let image = ImageBuffer::from_fn(20, 20, |x, y| Rgb([(x * 12) as u8, (y * 12) as u8, 7]));
        let file = write(&image.into(), Extras::default()).unwrap();
        assert_eq!(header(&file), (8, 2));
        let deep = ImageBuffer::from_pixel(2, 2, Rgb([0x1234_u16, 0xabcd, 7]));
        let file = write(&deep.clone().into(), Extras::default()).unwrap();
        assert_eq!(header(&file), (16, 2));
        assert_eq!(image::load_from_memory(&file).unwrap().into_rgb16(), deep);
        let gray = DynamicImage::new_luma8(3, 3);
        let file = write(&gray, Extras::default()).unwrap();
        assert_eq!(header(&file), (8, 0));
    }

    #[test]
    fn the_information_stays() {
        let profile = [7; 300];
        let extras = Extras {
            profile: Some(&profile),
            exif: Some(b"MM\0*\0\0\0\x08\0\0"),
            xmp: Some("<x:xmpmeta/>"),
        };
        let file = write(&DynamicImage::new_rgb8(1, 1), extras).unwrap();
        let mut decoder = image::codecs::png::PngDecoder::new(std::io::Cursor::new(file)).unwrap();
        use image::ImageDecoder as _;
        assert_eq!(decoder.icc_profile().unwrap().unwrap(), profile);
        assert_eq!(
            decoder.exif_metadata().unwrap().unwrap(),
            extras.exif.unwrap()
        );
        assert_eq!(decoder.xmp_metadata().unwrap().unwrap(), b"<x:xmpmeta/>");
    }
}
