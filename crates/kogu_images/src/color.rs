//! ICC profiles.

use image::{ColorType, DynamicImage, GrayAlphaImage, GrayImage, RgbImage, RgbaImage};
use moxcms::{ColorProfile, Layout, ProfileText, TransformOptions};

/// Returns the color space of the channels, such as `RGB ` or `GRAY`.
pub fn space(profile: &[u8]) -> Option<&[u8; 4]> {
    // The ICC specification puts the signature of the color space at byte 16.
    profile.get(16..20)?.first_chunk()
}

/// Returns the name of a profile, such as `Display P3`.
pub fn name(profile: &[u8]) -> Option<String> {
    let name = match ColorProfile::new_from_slice(profile).ok()?.description? {
        ProfileText::PlainString(text) => text,
        ProfileText::Localizable(texts) => {
            let english = texts.iter().find(|text| text.language == "en");
            english.or(texts.first())?.value.clone()
        }
        ProfileText::Description(text) => {
            if text.ascii_string.is_empty() {
                text.unicode_string
            } else {
                text.ascii_string
            }
        }
    };
    let name = name.trim_matches(['\0', ' ']);
    (!name.is_empty()).then(|| name.to_owned())
}

/// Converts the colors to sRGB with 8 bits. Returns `None` for a damaged profile.
pub fn to_srgb(image: &DynamicImage, profile: &[u8]) -> Option<DynamicImage> {
    let source = ColorProfile::new_from_slice(profile).ok()?;
    let target = ColorProfile::new_srgb();
    let (width, height) = (image.width(), image.height());
    let convert = |pixels: &[u8], from: Layout, to: Layout, channels: usize| {
        let transform = source
            .create_transform_8bit(from, &target, to, TransformOptions::default())
            .ok()?;
        let mut converted = vec![0; width as usize * height as usize * channels];
        transform.transform(pixels, &mut converted).ok()?;
        Some(converted)
    };
    match image.color() {
        ColorType::L8 | ColorType::L16 => {
            let gray: GrayImage = image.to_luma8();
            let pixels = convert(&gray, Layout::Gray, Layout::Rgb, 3)?;
            RgbImage::from_raw(width, height, pixels).map(Into::into)
        }
        ColorType::La8 | ColorType::La16 => {
            let gray: GrayAlphaImage = image.to_luma_alpha8();
            let pixels = convert(&gray, Layout::GrayAlpha, Layout::Rgba, 4)?;
            RgbaImage::from_raw(width, height, pixels).map(Into::into)
        }
        ColorType::Rgba8 | ColorType::Rgba16 | ColorType::Rgba32F => {
            let pixels = convert(&image.to_rgba8(), Layout::Rgba, Layout::Rgba, 4)?;
            RgbaImage::from_raw(width, height, pixels).map(Into::into)
        }
        _ => {
            let pixels = convert(&image.to_rgb8(), Layout::Rgb, Layout::Rgb, 3)?;
            RgbImage::from_raw(width, height, pixels).map(Into::into)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picture;

    #[test]
    fn converts_the_colors_of_display_p3() {
        let photo = picture::load("a", include_bytes!("../testdata/camera.jpg")).unwrap();
        let profile = photo.profile.unwrap();
        assert_eq!(space(&profile), Some(b"RGB "));
        assert_eq!(name(&profile).as_deref(), Some("Display P3"));
        let color = |r, g, b| {
            let image = RgbImage::from_pixel(1, 1, image::Rgb([r, g, b]));
            to_srgb(&image.into(), &profile).unwrap().into_rgb8()[(0, 0)].0
        };
        // `CGColor.converted(to:)` returns the same values for sRGB.
        let near =
            |left: [u8; 3], right: [u8; 3]| left.iter().zip(right).all(|(a, b)| a.abs_diff(b) <= 1);
        assert!(near(color(200, 100, 50), [215, 93, 31]));
        assert!(near(color(128, 128, 128), [128, 128, 128]));
    }

    #[test]
    fn a_damaged_profile_has_no_result() {
        let image = DynamicImage::new_rgba8(2, 2);
        for profile in [&b""[..], b"profile", &[0; 200]] {
            assert!(to_srgb(&image, profile).is_none());
            assert_eq!(name(profile), None);
        }
        assert_eq!(space(b"short"), None);
    }
}
