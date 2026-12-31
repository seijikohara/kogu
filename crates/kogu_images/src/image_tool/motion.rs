//! Animations in GIF, WebP, and PNG files.

use std::{io::Cursor, num::NonZeroU32, time::Duration};

use gif::{DisposalMethod, Repeat};
use image::{
    AnimationDecoder, DynamicImage, ImageFormat, RgbaImage,
    codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder},
    metadata::{LoopCount, Orientation},
};
use kogu_tool::{Control, Problem};
use oxideav_webp::{Frame, Metadata, WebpImage};

use super::write::{Failure, webp_options};

/// The search for the 256 colors of a GIF examines about as many pixels as the constant. A
/// small image needs all its pixels for a good result.
const COLOR_SAMPLES: u32 = 100_000;
/// The lowest and the highest distance of the examined pixels.
const COLOR_STEPS: (u32, u32) = (1, 30);
/// A GIF has no half-transparent pixels. A pixel below the limit becomes invisible.
const VISIBLE_ALPHA: u8 = 128;
/// The unit of the times in a GIF, in milliseconds.
const GIF_UNIT: u128 = 10;

/// The images of an animation. All images have the same size.
pub struct Motion {
    pub frames: Vec<(DynamicImage, Duration)>,
    /// How often the animation runs. `None` means without an end.
    pub plays: Option<NonZeroU32>,
}

/// Returns whether [`read`] knows the animations of a format.
pub fn is_readable(format: Option<ImageFormat>) -> bool {
    matches!(
        format,
        Some(ImageFormat::Gif | ImageFormat::WebP | ImageFormat::Png)
    )
}

/// Reads all images of an animation. Returns `None` for a damaged animation, for another
/// format, and for more than `greatest_pixels` pixels in all images.
///
/// # Errors
///
/// Returns a problem if the user canceled the tool.
pub fn read(
    content: &[u8],
    format: Option<ImageFormat>,
    orientation: Orientation,
    greatest_pixels: u64,
    control: &Control,
) -> Result<Option<Motion>, Problem> {
    let file = Cursor::new(content);
    let (frames, plays) = match format {
        Some(ImageFormat::Gif) => {
            let Ok(decoder) = GifDecoder::new(file) else {
                return Ok(None);
            };
            (decoder.into_frames(), gif_plays(content))
        }
        Some(ImageFormat::WebP) => {
            let Ok(decoder) = WebPDecoder::new(file) else {
                return Ok(None);
            };
            let plays = match decoder.loop_count() {
                LoopCount::Infinite => None,
                LoopCount::Finite(plays) => Some(plays),
            };
            (decoder.into_frames(), plays)
        }
        Some(ImageFormat::Png) => {
            let Ok(decoder) = PngDecoder::new(file).and_then(PngDecoder::apng) else {
                return Ok(None);
            };
            (decoder.into_frames(), png_plays(content))
        }
        _ => return Ok(None),
    };
    let mut motion = Motion {
        frames: Vec::new(),
        plays,
    };
    let mut pixels = 0;
    for frame in frames {
        control.check()?;
        let Ok(frame) = frame else {
            return Ok(None);
        };
        let delay = Duration::from(frame.delay());
        let image = frame.into_buffer();
        pixels += u64::from(image.width()) * u64::from(image.height());
        if pixels > greatest_pixels {
            return Ok(None);
        }
        let mut image = DynamicImage::from(image);
        image.apply_orientation(orientation);
        motion.frames.push((image, delay));
    }
    Ok((!motion.frames.is_empty()).then_some(motion))
}

fn gif_plays(content: &[u8]) -> Option<NonZeroU32> {
    let mut decoder = gif::Decoder::new(content).ok()?;
    // The number is between the header and the first image.
    decoder.next_frame_info().ok()?;
    match decoder.repeat() {
        Repeat::Infinite => None,
        // The file contains the number of repetitions after the first run.
        Repeat::Finite(repetitions) => NonZeroU32::new(u32::from(repetitions) + 1),
    }
}

fn png_plays(content: &[u8]) -> Option<NonZeroU32> {
    let reader = png::Decoder::new(Cursor::new(content)).read_info().ok()?;
    NonZeroU32::new(reader.info().animation_control()?.num_plays)
}

/// Writes a GIF. One image without a time becomes a still image.
///
/// # Errors
///
/// Returns a failure if an image is too large for a GIF.
pub fn write_gif(motion: &Motion, control: &Control) -> Result<Vec<u8>, Failure> {
    let side = |side: u32| u16::try_from(side).map_err(|_| Failure::Encoder);
    let (first, _) = motion.frames.first().ok_or(Failure::Encoder)?;
    let (width, height) = (side(first.width())?, side(first.height())?);
    let mut file = Vec::new();
    let mut encoder = gif::Encoder::new(&mut file, width, height, &[])?;
    let repeat = match motion.plays {
        None => Repeat::Infinite,
        Some(plays) => Repeat::Finite(u16::try_from(plays.get() - 1).unwrap_or(u16::MAX)),
    };
    if motion.frames.len() > 1 {
        encoder.set_repeat(repeat)?;
    }
    let step = first.width().saturating_mul(first.height()) / COLOR_SAMPLES;
    let step = i32::try_from(step.clamp(COLOR_STEPS.0, COLOR_STEPS.1)).unwrap_or(1);
    for (image, delay) in &motion.frames {
        control.check()?;
        let mut pixels = image.to_rgba8();
        let mut is_transparent = false;
        for pixel in pixels.pixels_mut() {
            if pixel.0[3] < VISIBLE_ALPHA {
                pixel.0 = [0; 4];
                is_transparent = true;
            }
        }
        let mut frame = gif::Frame::from_rgba_speed(width, height, &mut pixels, step);
        frame.delay = u16::try_from(delay.as_millis() / GIF_UNIT).unwrap_or(u16::MAX);
        if is_transparent {
            // The next image must not show the pixels of the present one.
            frame.dispose = DisposalMethod::Background;
        }
        encoder.write_frame(&frame)?;
    }
    drop(encoder);
    Ok(file)
}

/// Writes an animated WebP.
///
/// # Errors
///
/// Returns a failure if an image is too large for a WebP.
pub fn write_webp(motion: Motion, quality: u8, metadata: Metadata) -> Result<Vec<u8>, Failure> {
    let plays = motion.plays.map_or(0, NonZeroU32::get);
    let options = webp_options(quality).with_loop_count(u16::try_from(plays).unwrap_or(u16::MAX));
    let frames = motion.frames.into_iter().map(|(image, delay)| {
        let image: RgbaImage = image.into_rgba8();
        let (width, height) = image.dimensions();
        let image = WebpImage::from_rgba8(width, height, image.into_raw())?;
        let image = image.with_metadata(metadata.clone());
        Ok(Frame::new(image, Some(delay)))
    });
    let frames = frames.collect::<Result<Vec<_>, Failure>>()?;
    Ok(oxideav_webp::encode_animation(&frames, &options)?)
}
