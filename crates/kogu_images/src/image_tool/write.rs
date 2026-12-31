//! The encoders.

use std::io::Cursor;

use image::{
    ColorType, DynamicImage, ExtendedColorType, ImageEncoder, Rgb, RgbImage, RgbaImage,
    codecs::{
        avif::AvifEncoder,
        bmp::BmpEncoder,
        ico::{IcoEncoder, IcoFrame},
        jpeg::JpegEncoder,
        tiff::TiffEncoder,
    },
    imageops,
};
use kogu_tool::{Control, Problem};
use oxideav_webp::{EncodeOptions, Metadata, WebpImage};

use super::{
    motion::{self, Motion},
    resize::{Fit, Wish},
    target::Target,
};
use crate::png_file::{self, Extras};

/// The speed of the AVIF encoder, from 1 (slow, small files) to 10.
const AVIF_SPEED: u8 = 8;
/// The effort of the WebP encoder, from 0 (fast) to 6. The next level needs twice the time
/// for files that are 3% smaller.
const WEBP_EFFORT: u8 = 4;
/// The value that selects the encoder without loss for WebP.
pub const LOSSLESS_QUALITY: u8 = 100;
/// The sides of the images in an icon. Browsers and Windows use them.
const ICON_SIDES: [u32; 6] = [16, 32, 48, 64, 128, 256];
/// The longest Exif data. A JPEG stores the length in 16 bits, together with 8 other bytes.
pub const EXIF_LIMIT: usize = 65_000;

/// The reason why an encoder wrote no file.
pub enum Failure {
    /// The user canceled the tool, or an image is not usable.
    Problem(Problem),
    /// The encoder refused the image.
    Encoder,
}

impl From<Problem> for Failure {
    fn from(problem: Problem) -> Self {
        Self::Problem(problem)
    }
}

macro_rules! encoder_failures {
    ($($type:ty),*) => {
        $(impl From<$type> for Failure {
            fn from(_: $type) -> Self {
                Self::Encoder
            }
        })*
    };
}

encoder_failures!(
    fast_image_resize::ResizeError,
    gif::EncodingError,
    image::ImageError,
    oxideav_webp::Error,
    png::EncodingError
);

/// The pixels and the information of a new file. The image has 8 or 16 bits per color.
pub struct Job<'a> {
    pub image: DynamicImage,
    pub profile: Option<&'a [u8]>,
    pub exif: Option<&'a [u8]>,
    pub quality: u8,
    /// Whether an icon contains only the size of the image.
    pub has_one_size: bool,
}

/// Writes an image with the format.
///
/// # Errors
///
/// Returns a failure if the encoder refuses the image.
pub fn write(job: Job<'_>, target: Target, control: &Control) -> Result<Vec<u8>, Failure> {
    let mut file = Cursor::new(Vec::new());
    match target {
        Target::Png => {
            let extras = Extras {
                profile: job.profile,
                exif: job.exif,
            };
            return Ok(png_file::write(&job.image, extras)?);
        }
        Target::Jpeg => {
            let mut encoder = JpegEncoder::new_with_quality(&mut file, job.quality);
            add_information(&mut encoder, &job);
            match job.image.color() {
                ColorType::L8 | ColorType::L16 | ColorType::La8 | ColorType::La16 => {
                    job.image.into_luma8().write_with_encoder(encoder)?;
                }
                _ => job.image.into_rgb8().write_with_encoder(encoder)?,
            }
        }
        Target::WebP => {
            let metadata = webp_metadata(job.profile, job.exif);
            let (width, height) = (job.image.width(), job.image.height());
            let image = if job.image.color().has_alpha() {
                WebpImage::from_rgba8(width, height, job.image.into_rgba8().into_raw())?
            } else {
                WebpImage::from_rgb8(width, height, job.image.into_rgb8().into_raw())?
            };
            let image = image.with_metadata(metadata);
            return Ok(oxideav_webp::encode(&image, &webp_options(job.quality))?);
        }
        Target::Avif => {
            let encoder = AvifEncoder::new_with_speed_quality(&mut file, AVIF_SPEED, job.quality);
            let mut encoder = encoder.with_num_threads(None);
            add_information(&mut encoder, &job);
            in_bytes(job.image).write_with_encoder(encoder)?;
        }
        Target::Tiff => {
            let mut encoder = TiffEncoder::new(&mut file);
            add_information(&mut encoder, &job);
            // The encoder knows no transparent gray.
            let image = match job.image.color() {
                ColorType::La8 => job.image.into_rgba8().into(),
                ColorType::La16 => job.image.into_rgba16().into(),
                _ => job.image,
            };
            image.write_with_encoder(encoder)?;
        }
        Target::Gif => {
            let motion = Motion {
                frames: vec![(job.image, std::time::Duration::ZERO)],
                plays: None,
            };
            return motion::write_gif(&motion, control);
        }
        Target::Bmp => in_bytes(job.image).write_with_encoder(BmpEncoder::new(&mut file))?,
        Target::Ico => return write_icon(job),
    }
    Ok(file.into_inner())
}

/// Adds the information that the encoder can write.
fn add_information(encoder: &mut impl ImageEncoder, job: &Job<'_>) {
    // The caller already removed the information that a format does not know.
    if let Some(profile) = job.profile {
        let _ = encoder.set_icc_profile(profile.to_vec());
    }
    if let Some(exif) = job.exif {
        let _ = encoder.set_exif_metadata(exif.to_vec());
    }
}

/// Returns the image with 8 bits per color and without gray.
fn in_bytes(image: DynamicImage) -> DynamicImage {
    if image.color().has_alpha() {
        image.into_rgba8().into()
    } else {
        image.into_rgb8().into()
    }
}

/// Returns the options for a quality from 1 to 100.
pub fn webp_options(quality: u8) -> EncodeOptions {
    let options = EncodeOptions::default()
        .with_effort(WEBP_EFFORT)
        // The number of the processors.
        .with_threads(0);
    if quality >= LOSSLESS_QUALITY {
        options.with_lossless()
    } else {
        options.with_quality(f32::from(quality))
    }
}

pub fn webp_metadata(profile: Option<&[u8]>, exif: Option<&[u8]>) -> Metadata {
    Metadata::new()
        .with_icc(profile.map(<[u8]>::to_vec))
        .with_exif(exif.map(<[u8]>::to_vec))
}

fn write_icon(job: Job<'_>) -> Result<Vec<u8>, Failure> {
    let image = DynamicImage::from(job.image.into_rgba8());
    let images = if job.has_one_size {
        vec![image]
    } else {
        icon_images(&image)?
    };
    let frames = images.iter().map(|image| {
        // An icon must not contain a PNG with a palette.
        let (width, height) = (image.width(), image.height());
        let color = ExtendedColorType::Rgba8;
        Ok(IcoFrame::as_png(image.as_bytes(), width, height, color)?)
    });
    let frames = frames.collect::<Result<Vec<_>, Failure>>()?;
    let mut file = Vec::new();
    IcoEncoder::new(&mut file).encode_images(&frames)?;
    Ok(file)
}

/// Returns the sides of the images in an icon. No image is larger than the original.
pub fn icon_sides(width: u32, height: u32) -> Vec<u32> {
    let side = width.max(height);
    let sides: Vec<_> = ICON_SIDES
        .into_iter()
        .filter(|icon| *icon <= side)
        .collect();
    if sides.is_empty() { vec![side] } else { sides }
}

/// Returns the image in all sizes of an icon. A transparent border makes the images square.
fn icon_images(image: &DynamicImage) -> Result<Vec<DynamicImage>, Failure> {
    let sides = icon_sides(image.width(), image.height());
    let images = sides.into_iter().map(|side| {
        let wish = Wish {
            width: Some(side),
            height: Some(side),
            fit: Fit::Inside,
        };
        let small = wish.apply(image.clone())?.into_rgba8();
        let mut square = RgbaImage::new(side, side);
        let left = i64::from((side - small.width()) / 2);
        let top = i64::from((side - small.height()) / 2);
        imageops::replace(&mut square, &small, left, top);
        Ok(square.into())
    });
    images.collect()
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

/// Removes alpha values without an effect. They make a file larger.
pub fn without_empty_alpha(image: DynamicImage) -> DynamicImage {
    let is_opaque = match &image {
        DynamicImage::ImageLumaA8(pixels) => pixels.pixels().all(|pixel| pixel.0[1] == u8::MAX),
        DynamicImage::ImageLumaA16(pixels) => pixels.pixels().all(|pixel| pixel.0[1] == u16::MAX),
        DynamicImage::ImageRgba8(pixels) => pixels.pixels().all(|pixel| pixel.0[3] == u8::MAX),
        DynamicImage::ImageRgba16(pixels) => pixels.pixels().all(|pixel| pixel.0[3] == u16::MAX),
        _ => false,
    };
    match image {
        image if !is_opaque => image,
        DynamicImage::ImageLumaA8(_) => image.into_luma8().into(),
        DynamicImage::ImageLumaA16(_) => image.into_luma16().into(),
        DynamicImage::ImageRgba16(_) => image.into_rgb16().into(),
        _ => image.into_rgb8().into(),
    }
}
