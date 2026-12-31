//! The pixels of an image file.

use std::io::Cursor;

use image::{
    ColorType, DynamicImage, ImageDecoder as _, ImageError, ImageFormat, ImageReader, Limits, Rgb,
    RgbImage, RgbaImage, metadata::Orientation,
};
use kogu_macos::ImageFailure;
use kogu_tool::{Problem, format};

use crate::color;

/// The longest file, in bytes. An image with [`PIXELS_LIMIT`] pixels and 16 bits per color
/// has 800 MB without compression.
pub const FILE_LIMIT: u64 = 1_000_000_000;
/// The largest image. A conversion needs up to 8 bytes per pixel for each copy.
pub const PIXELS_LIMIT: u64 = 100_000_000;
/// The memory that a decoder can use, in bytes. It is sufficient for [`PIXELS_LIMIT`].
const MEMORY_LIMIT: u64 = 2_000_000_000;
/// The part of a file that contains the first element of a vector image.
const VECTOR_START: usize = 4_096;
/// The extensions of raw photos that start as a TIFF. The first image in such a file is
/// only a small preview, so macOS decodes the photo.
const RAW_EXTENSIONS: &[&str] = &[
    "3fr", "arw", "cr2", "dcr", "dng", "erf", "nef", "nrw", "pef", "sr2", "srw",
];

/// An image from a file.
pub struct Loaded {
    /// The name of the format, such as `JPEG`.
    pub format: String,
    /// The format, if the crate `image` decodes it.
    pub known: Option<ImageFormat>,
    /// The pixels in the order of the file. The colors have 8 or 16 bits.
    pub image: DynamicImage,
    /// How to rotate the pixels.
    pub orientation: Orientation,
    /// The ICC profile. It always belongs to the channels of `image`.
    pub profile: Option<Vec<u8>>,
}

impl Loaded {
    /// Returns the image as the user sees it.
    pub fn upright(mut self) -> DynamicImage {
        self.image.apply_orientation(self.orientation);
        self.image
    }
}

/// Finds a format that the crate `image` decodes.
pub fn known_format(content: &[u8]) -> Option<ImageFormat> {
    let format = image::guess_format(content).ok()?;
    let is_known = matches!(
        format,
        ImageFormat::Png
            | ImageFormat::Jpeg
            | ImageFormat::WebP
            | ImageFormat::Gif
            | ImageFormat::Bmp
            | ImageFormat::Tiff
            | ImageFormat::Ico
    );
    is_known.then_some(format)
}

/// Returns the name of a format. The first bytes decide, because the name of a file can be
/// wrong. `None` means that the bytes are not the start of a common image.
pub fn format_name(content: &[u8]) -> Option<&'static str> {
    if let Some(format) = known_format(content) {
        return Some(match format {
            ImageFormat::Png => "PNG",
            ImageFormat::Jpeg => "JPEG",
            ImageFormat::WebP => "WebP",
            ImageFormat::Gif => "GIF",
            ImageFormat::Bmp => "BMP",
            ImageFormat::Tiff => "TIFF",
            _ => "ICO",
        });
    }
    if content.get(4..8) == Some(b"ftyp") {
        return match content.get(8..12)? {
            b"avif" | b"avis" => Some("AVIF"),
            b"heic" | b"heix" | b"heim" | b"heis" | b"hevc" | b"hevx" | b"mif1" | b"msf1" => {
                Some("HEIC")
            }
            _ => None,
        };
    }
    if content.starts_with(b"\0\0\0\x0cJXL ") || content.starts_with(b"\xff\x0a") {
        return Some("JPEG XL");
    }
    content
        .starts_with(b"\0\0\0\x0cjP  \r\n\x87\n")
        .then_some("JPEG 2000")
}

/// Reads the width and the height without the pixels. Returns `None` if only macOS knows the
/// format.
pub fn size(content: &[u8]) -> Option<(u32, u32)> {
    let format = known_format(content)?;
    let reader = ImageReader::with_format(Cursor::new(content), format);
    reader.into_dimensions().ok()
}

/// Decodes the first image of a file. `name` is the name of the file for the messages.
///
/// # Errors
///
/// Returns a problem if the file is no image, is damaged, or has too many pixels.
pub fn load(name: &str, content: &[u8]) -> Result<Loaded, Problem> {
    let extension = name.rsplit_once('.').map(|(_, extension)| extension);
    let is_raw = extension.is_some_and(|extension| {
        let mut known = RAW_EXTENSIONS.iter();
        known.any(|raw| raw.eq_ignore_ascii_case(extension))
    });
    if is_raw {
        return load_with_macos(name, content);
    }
    if let Some(format) = known_format(content) {
        let loaded = load_known(name, content, format);
        // The crate `image` refuses an icon without transparency. macOS reads the usual
        // sizes.
        return loaded.or_else(|problem| match format {
            ImageFormat::Ico => load_with_macos(name, content).map_err(|_| problem),
            _ => Err(problem),
        });
    }
    if content.starts_with(b"%PDF") {
        let message = format!("{name} is a PDF document, not an image.");
        return Err(Problem::new(message).hint("Export the page as a PNG with Preview first."));
    }
    let start = &content[..content.len().min(VECTOR_START)];
    if start.windows(4).any(|part| part == b"<svg") {
        let message = format!("{name} is a vector image without pixels.");
        return Err(Problem::new(message).hint("Export the drawing as a PNG first."));
    }
    load_with_macos(name, content)
}

fn load_known(name: &str, content: &[u8], format: ImageFormat) -> Result<Loaded, Problem> {
    let failure = |error: ImageError| match error {
        ImageError::Limits(_) => Problem::new(format!(
            "{name} needs more than {} of memory.",
            format::bytes(MEMORY_LIMIT)
        ))
        .hint("Choose a smaller image."),
        _ => damaged(name),
    };
    let reader = || {
        let mut limits = Limits::no_limits();
        limits.max_alloc = Some(MEMORY_LIMIT);
        let mut reader = ImageReader::with_format(Cursor::new(content), format);
        reader.limits(limits);
        reader
    };
    let (width, height) = reader().into_dimensions().map_err(failure)?;
    check_size(name, width, height)?;
    let mut decoder = reader().into_decoder().map_err(failure)?;
    // Damaged information next to the pixels does not prevent the conversion.
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let profile = decoder.icc_profile().ok().flatten();
    let space = profile.as_deref().and_then(color::space).copied();
    let is_gray = !decoder.color_type().has_color();
    if space.is_some_and(|space| !matches!(&space, b"RGB " | b"GRAY")) {
        // Only macOS converts CMYK colors with their profile.
        if let Ok(loaded) = load_with_macos(name, content) {
            return Ok(loaded);
        }
    }
    let image = DynamicImage::from_decoder(decoder).map_err(failure)?;
    let image = match (image.color(), space.as_ref()) {
        (ColorType::Rgb32F, _) => image.into_rgb16().into(),
        (ColorType::Rgba32F, _) => image.into_rgba16().into(),
        (ColorType::L8, Some(b"RGB ")) => image.into_rgb8().into(),
        (ColorType::La8, Some(b"RGB ")) => image.into_rgba8().into(),
        (ColorType::L16, Some(b"RGB ")) => image.into_rgb16().into(),
        (ColorType::La16, Some(b"RGB ")) => image.into_rgba16().into(),
        _ => image,
    };
    Ok(Loaded {
        format: format_name(content).unwrap_or_default().to_owned(),
        known: Some(format),
        image,
        orientation,
        profile: profile.filter(|_| match space.as_ref() {
            Some(b"RGB ") => true,
            Some(b"GRAY") => is_gray,
            _ => false,
        }),
    })
}

fn load_with_macos(name: &str, content: &[u8]) -> Result<Loaded, Problem> {
    let pixels =
        kogu_macos::read_image(content, PIXELS_LIMIT).map_err(|failure| match failure {
            // The start of the file is correct, so the rest is wrong.
            ImageFailure::Unknown if format_name(content).is_some() => damaged(name),
            ImageFailure::Unknown => Problem::new(format!(
                "{name} is not an image, or macOS does not know its format."
            ))
            .hint("Choose a PNG, JPEG, WebP, HEIC, or AVIF file."),
            ImageFailure::TooLarge { width, height } => too_large(name, width, height),
            ImageFailure::CutOff => cut_off(),
            ImageFailure::Damaged => damaged(name),
        })?;
    let image = RgbaImage::from_raw(pixels.width, pixels.height, pixels.pixels)
        .ok_or_else(|| damaged(name))?;
    let image = DynamicImage::from(image);
    let extension = name.rsplit_once('.').map(|(_, extension)| extension);
    // A raw photo has the first bytes of a TIFF.
    let format = format_name(content).filter(|format| *format != "TIFF");
    let extension = || extension.unwrap_or("Image").to_uppercase();
    Ok(Loaded {
        format: format.map_or_else(extension, str::to_owned),
        known: None,
        image: if pixels.has_alpha {
            image
        } else {
            image.into_rgb8().into()
        },
        orientation: Orientation::from_exif(pixels.orientation)
            .unwrap_or(Orientation::NoTransforms),
        profile: pixels.color_profile,
    })
}

/// Returns a problem if the image is larger than [`PIXELS_LIMIT`].
///
/// # Errors
///
/// Returns a problem with the memory that the image needs.
pub fn check_size(name: &str, width: u32, height: u32) -> Result<(), Problem> {
    if width == 0 || height == 0 {
        Err(damaged(name))
    } else if u64::from(width) * u64::from(height) > PIXELS_LIMIT {
        Err(too_large(name, width, height))
    } else {
        Ok(())
    }
}

fn too_large(name: &str, width: u32, height: u32) -> Problem {
    const PIXEL_BYTES: u64 = 4;
    let memory = u64::from(width)
        .saturating_mul(u64::from(height))
        .saturating_mul(PIXEL_BYTES);
    Problem::new(format!(
        "{name} has {} pixels and needs {} of memory.",
        dimensions(width, height),
        format::bytes(memory)
    ))
    .hint(format!(
        "Choose an image with {} pixels or fewer.",
        format::number(PIXELS_LIMIT)
    ))
}

fn damaged(name: &str) -> Problem {
    Problem::new(format!("{name} is damaged or not complete."))
        .hint("Copy or export the image again.")
}

fn cut_off() -> Problem {
    Problem::new("The file ends too early, so a part of the picture is missing.")
        .hint("Copy or export the image again.")
}

/// Puts the image on a white background.
pub fn on_white(image: DynamicImage) -> DynamicImage {
    let pixels = image.into_rgba8();
    RgbImage::from_fn(pixels.width(), pixels.height(), |x, y| {
        let [red, green, blue, alpha] = pixels[(x, y)].0;
        let mix = |color: u8| {
            let (color, alpha) = (u32::from(color), u32::from(alpha));
            let mixed = (color * alpha + 255 * (255 - alpha) + 127) / 255;
            u8::try_from(mixed).unwrap_or(u8::MAX)
        };
        Rgb([red, green, blue].map(mix))
    })
    .into()
}

/// Returns a size such as `1,600 × 900`.
pub fn dimensions(width: u32, height: u32) -> String {
    let (width, height) = (u64::from(width), u64::from(height));
    format!("{} × {}", format::number(width), format::number(height))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::GrayImage;

    pub const HEIC: &[u8] = include_bytes!("../testdata/camera.heic");
    pub const JPEG: &[u8] = include_bytes!("../testdata/camera.jpg");
    pub const AVIF: &[u8] = include_bytes!("../testdata/camera.avif");

    fn written(image: &DynamicImage, format: ImageFormat) -> Vec<u8> {
        let mut file = Cursor::new(Vec::new());
        image.write_to(&mut file, format).unwrap();
        file.into_inner()
    }

    #[test]
    fn each_format_has_the_same_pixels() {
        let image: DynamicImage = RgbImage::from_fn(32, 32, |x, _| {
            Rgb(if x < 16 { [200, 30, 40] } else { [255; 3] })
        })
        .into();
        for (format, name) in [
            (ImageFormat::Png, "PNG"),
            (ImageFormat::Jpeg, "JPEG"),
            (ImageFormat::WebP, "WebP"),
            (ImageFormat::Gif, "GIF"),
            (ImageFormat::Bmp, "BMP"),
            (ImageFormat::Tiff, "TIFF"),
            (ImageFormat::Ico, "ICO"),
        ] {
            let loaded = load(name, &written(&image, format)).unwrap();
            assert_eq!(loaded.format, name);
            let pixels = loaded.upright().into_rgb8();
            assert_eq!(pixels.dimensions(), (32, 32));
            let near = pixels[(2, 5)].0.iter().zip([200, 30, 40]);
            assert!(
                near.into_iter()
                    .all(|(left, right)| left.abs_diff(right) < 6)
            );
        }
    }

    #[test]
    fn a_photo_is_upright_and_keeps_its_colors() {
        // The quarters of the pixels are red, green, blue, and white. The orientation 6
        // turns them clockwise, so the first row becomes blue and red.
        for (content, name) in [(HEIC, "HEIC"), (JPEG, "JPEG")] {
            let loaded = load("photo", content).unwrap();
            assert_eq!(loaded.format, name);
            assert_eq!(loaded.orientation, Orientation::Rotate90);
            assert!(loaded.profile.is_some());
            let image = loaded.upright().into_rgb8();
            assert_eq!(image.dimensions(), (48, 64));
            assert!(image[(8, 8)].0[2] > 230 && image[(8, 8)].0[0] < 30);
            assert!(image[(40, 8)].0[0] > 230 && image[(40, 8)].0[2] < 30);
        }
        assert_eq!(load("photo", AVIF).unwrap().format, "AVIF");
    }

    #[test]
    fn a_profile_must_belong_to_the_channels() {
        let profile = load("photo", JPEG).unwrap().profile.unwrap();
        let gray = GrayImage::from_pixel(4, 4, image::Luma([9]));
        let mut file = Vec::new();
        let mut encoder = image::codecs::png::PngEncoder::new(&mut file);
        image::ImageEncoder::set_icc_profile(&mut encoder, profile).unwrap();
        gray.write_with_encoder(encoder).unwrap();
        let loaded = load("gray.png", &file).unwrap();
        assert!(loaded.profile.is_some());
        assert_eq!(loaded.image.color(), ColorType::Rgb8);
    }

    #[test]
    fn a_wrong_file_has_a_clear_message() {
        let message = |content: &[u8]| load("a.x", content).err().unwrap().message;
        let unknown = "a.x is not an image, or macOS does not know its format.";
        assert_eq!(message(b""), unknown);
        assert_eq!(message(b"no picture"), unknown);
        assert_eq!(message(b"%PDF-1.7"), "a.x is a PDF document, not an image.");
        let vector = b"<?xml version=\"1.0\"?><svg/>";
        assert_eq!(message(vector), "a.x is a vector image without pixels.");
        let damaged = "a.x is damaged or not complete.";
        assert_eq!(message(&JPEG[..200]), damaged);
        let cut_off = "The file ends too early, so a part of the picture is missing.";
        assert_eq!(message(&HEIC[..1000]), cut_off);
    }

    #[test]
    fn refuses_a_very_large_image() {
        // The header of a BMP with 20,000 × 10,000 pixels, without the pixels.
        let mut file = written(&DynamicImage::new_rgb8(1, 1), ImageFormat::Bmp);
        file[18..22].copy_from_slice(&20_000_u32.to_le_bytes());
        file[22..26].copy_from_slice(&10_000_u32.to_le_bytes());
        let problem = load("wide.bmp", &file).err().unwrap();
        assert_eq!(
            problem.message,
            "wide.bmp has 20,000 × 10,000 pixels and needs 800.0 MB of memory."
        );
    }

    #[test]
    fn changed_bytes_do_not_stop_the_app() {
        let small = DynamicImage::new_rgba8(9, 9);
        let mut files = vec![JPEG.to_vec(), HEIC.to_vec(), AVIF.to_vec()];
        for format in [ImageFormat::Png, ImageFormat::Gif, ImageFormat::Tiff] {
            files.push(written(&small, format));
        }
        for file in files {
            for position in (4..file.len()).step_by(file.len() / 40 + 1) {
                let mut changed = file.clone();
                changed[position] ^= 0xff;
                let _ = load("a", &changed);
                let _ = load("a", &file[..position]);
            }
        }
    }
}
