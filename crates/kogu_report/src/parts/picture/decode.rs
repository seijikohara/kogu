//! The pixels of an image file.

use std::{io::Cursor, sync::Arc};

use gpui_kit::{ImageFormat, RenderImage, Size, SvgRenderer, size};
use image::{DynamicImage, Frame, ImageDecoder as _, ImageReader, RgbaImage, imageops};

/// A picture with shorter sides is so small that the user cannot see its pixels.
const ENLARGED_SIDE: u32 = 256;
/// The longest side of the drawn pixels. A graphics card does not accept much more.
const GREATEST_SIDE: u32 = 8_192;
/// The renderer draws a vector image with more pixels for screens with a high resolution.
const VECTOR_PIXELS: u32 = 2;
/// The part of a file that contains the first element of an SVG.
const VECTOR_START: usize = 4_096;

/// An image that the window can draw.
pub struct Decoded {
    pub image: Arc<RenderImage>,
    /// The size in the file.
    pub size: Size<u32>,
    /// The size on the screen. A small picture is larger there.
    pub shown: Size<u32>,
}

/// Finds the format with the first bytes. The name of the file can be wrong.
pub fn format_of(content: &[u8]) -> Option<ImageFormat> {
    if let Ok(format) = image::guess_format(content) {
        return match format {
            image::ImageFormat::Png => Some(ImageFormat::Png),
            image::ImageFormat::Jpeg => Some(ImageFormat::Jpeg),
            image::ImageFormat::WebP => Some(ImageFormat::Webp),
            image::ImageFormat::Gif => Some(ImageFormat::Gif),
            image::ImageFormat::Bmp => Some(ImageFormat::Bmp),
            image::ImageFormat::Tiff => Some(ImageFormat::Tiff),
            _ => None,
        };
    }
    let start = &content[..content.len().min(VECTOR_START)];
    let is_vector = start.windows(4).any(|part| part == b"<svg");
    is_vector.then_some(ImageFormat::Svg)
}

/// Returns the name of a format for the user.
pub fn format_name(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::Png => "PNG",
        ImageFormat::Jpeg => "JPEG",
        ImageFormat::Webp => "WebP",
        ImageFormat::Gif => "GIF",
        ImageFormat::Svg => "SVG",
        ImageFormat::Bmp => "BMP",
        ImageFormat::Tiff => "TIFF",
        ImageFormat::Ico => "ICO",
        ImageFormat::Pnm => "PNM",
    }
}

/// Reads the first image of a file. Returns `None` for a damaged file.
pub fn decode(content: &[u8], format: ImageFormat, renderer: &SvgRenderer) -> Option<Decoded> {
    if format == ImageFormat::Svg {
        return decode_vector(content, renderer);
    }
    let mut decoder = ImageReader::new(Cursor::new(content))
        .with_guessed_format()
        .ok()?
        .into_decoder()
        .ok()?;
    // A camera writes the direction of the picture next to the pixels.
    let orientation = decoder.orientation().ok()?;
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    image.apply_orientation(orientation);
    let (width, height) = (image.width(), image.height());
    let factor = enlargement(width, height)?;
    let shown = size(width * factor, height * factor);
    let mut pixels = if factor > 1 {
        // The modules of a QR code must keep their sharp edges.
        let filter = imageops::FilterType::Nearest;
        imageops::resize(&image.into_rgba8(), shown.width, shown.height, filter)
    } else if width.max(height) > GREATEST_SIDE {
        image.thumbnail(GREATEST_SIDE, GREATEST_SIDE).into_rgba8()
    } else {
        image.into_rgba8()
    };
    swap_red_and_blue(&mut pixels);
    Some(Decoded {
        image: Arc::new(RenderImage::new([Frame::new(pixels)])),
        size: size(width, height),
        shown,
    })
}

fn decode_vector(content: &[u8], renderer: &SvgRenderer) -> Option<Decoded> {
    let image = renderer.render_single_frame(content, 1.).ok()?;
    let pixels = image.size(0);
    let side = |pixels: i32| {
        u32::try_from(pixels)
            .ok()
            .map(|side| side.div_ceil(VECTOR_PIXELS))
    };
    let (width, height) = (side(pixels.width.0)?, side(pixels.height.0)?);
    let factor = enlargement(width, height)?;
    let image = if factor > 1 {
        renderer.render_single_frame(content, factor as f32).ok()?
    } else {
        image
    };
    Some(Decoded {
        image,
        size: size(width, height),
        shown: size(width * factor, height * factor),
    })
}

/// Returns the factor for the screen, or `None` for an empty picture.
fn enlargement(width: u32, height: u32) -> Option<u32> {
    let side = width.max(height);
    (width > 0 && height > 0).then(|| (ENLARGED_SIDE / side).max(1))
}

/// Changes the order of the colors to the order of the window.
fn swap_red_and_blue(pixels: &mut RgbaImage) {
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn renderer() -> SvgRenderer {
        SvgRenderer::new(Arc::new(()))
    }

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut file = Cursor::new(Vec::new());
        let pixels = RgbaImage::from_pixel(width, height, image::Rgba([255, 0, 10, 255]));
        pixels.write_to(&mut file, image::ImageFormat::Png).unwrap();
        file.into_inner()
    }

    #[test]
    fn only_a_small_picture_becomes_larger() {
        let shown = |width, height| {
            let content = png(width, height);
            let format = format_of(&content).unwrap();
            assert_eq!(format, ImageFormat::Png);
            let decoded = decode(&content, format, &renderer()).unwrap();
            assert_eq!(decoded.size, size(width, height));
            assert_eq!(&decoded.image.as_bytes(0).unwrap()[..4], [10, 0, 255, 255]);
            (decoded.shown.width, decoded.shown.height)
        };
        assert_eq!(shown(41, 41), (246, 246));
        assert_eq!(shown(100, 10), (200, 20));
        assert_eq!(shown(300, 2), (300, 2));
    }

    #[test]
    fn a_vector_image_has_the_size_of_its_file() {
        let content = br##"<?xml version="1.0"?>
            <svg xmlns="http://www.w3.org/2000/svg" width="40" height="20">
            <rect width="40" height="20" fill="#f00"/></svg>"##;
        assert_eq!(format_of(content), Some(ImageFormat::Svg));
        let decoded = decode(content, ImageFormat::Svg, &renderer()).unwrap();
        assert_eq!(decoded.size, size(40, 20));
        assert_eq!(decoded.shown, size(240, 120));
        assert_eq!(decoded.image.size(0).width.0, 480);
    }

    #[test]
    fn a_damaged_file_has_no_picture() {
        let content = png(300, 300);
        let half = &content[..content.len() / 2];
        assert!(decode(half, ImageFormat::Png, &renderer()).is_none());
        assert_eq!(format_of(b"no picture"), None);
        assert!(decode(b"<svg", ImageFormat::Svg, &renderer()).is_none());
    }
}
