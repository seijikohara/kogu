//! The size of the new image.

use fast_image_resize::{IntoImageView as _, ResizeOptions, Resizer};
use image::DynamicImage;
use kogu_tool::Choice;

/// How the image fits into the given width and height.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fit {
    /// The complete image is visible, and one side can be shorter.
    #[default]
    Inside,
    /// The image has the exact size. The tool cuts the parts outside.
    Fill,
    /// The image has the exact size. The tool changes its proportions.
    Stretch,
}

impl Fit {
    /// The values of the field.
    pub const CHOICES: &[Choice] = &[
        Choice::new("inside", "Fit inside"),
        Choice::new("fill", "Fill and crop"),
        Choice::new("stretch", "Stretch"),
    ];

    /// Returns the value of a choice.
    pub fn from_choice(id: &str) -> Self {
        match id {
            "fill" => Self::Fill,
            "stretch" => Self::Stretch,
            _ => Self::Inside,
        }
    }
}

/// The size that the user wants. A missing side follows from the other one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wish {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fit: Fit,
}

impl Wish {
    /// Returns the size for an image.
    pub fn size(self, width: u32, height: u32) -> (u32, u32) {
        let scaled = |side: u32, wanted: u32, other: u32| {
            // The rounded result is at least one pixel.
            let product = u64::from(side) * u64::from(wanted) + u64::from(other) / 2;
            let scaled = product.checked_div(u64::from(other)).unwrap_or(1);
            u32::try_from(scaled.max(1)).unwrap_or(u32::MAX)
        };
        match (self.width, self.height) {
            (None, None) => (width, height),
            (Some(wanted), None) => (wanted, scaled(height, wanted, width)),
            (None, Some(wanted)) => (scaled(width, wanted, height), wanted),
            (Some(wanted_width), Some(wanted_height)) => {
                if self.fit != Fit::Inside {
                    return (wanted_width, wanted_height);
                }
                let is_wide = u64::from(width) * u64::from(wanted_height)
                    > u64::from(height) * u64::from(wanted_width);
                if is_wide {
                    (wanted_width, scaled(height, wanted_width, width))
                } else {
                    (scaled(width, wanted_height, height), wanted_height)
                }
            }
        }
    }

    /// Changes the size of an image.
    ///
    /// # Errors
    ///
    /// Returns an error if the resizer does not know the type of the colors.
    pub fn apply(
        self,
        image: DynamicImage,
    ) -> Result<DynamicImage, fast_image_resize::ResizeError> {
        let (width, height) = self.size(image.width(), image.height());
        if (width, height) == (image.width(), image.height()) {
            return Ok(image);
        }
        let mut options = ResizeOptions::new();
        if self.fit == Fit::Fill {
            const CENTER: (f64, f64) = (0.5, 0.5);
            options = options.fit_into_destination(Some(CENTER));
        }
        let mut resized = DynamicImage::new(width, height, image.color());
        debug_assert_eq!(resized.pixel_type(), image.pixel_type());
        Resizer::new().resize(&image, &mut resized, &options)?;
        Ok(resized)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage, Rgba, RgbaImage};

    fn wish(width: u32, height: u32, fit: Fit) -> Wish {
        let side = |side| (side > 0).then_some(side);
        Wish {
            width: side(width),
            height: side(height),
            fit,
        }
    }

    #[test]
    fn a_missing_side_keeps_the_proportions() {
        for fit in [Fit::Inside, Fit::Fill, Fit::Stretch] {
            assert_eq!(wish(0, 0, fit).size(1600, 900), (1600, 900));
            assert_eq!(wish(800, 0, fit).size(1600, 900), (800, 450));
            assert_eq!(wish(0, 300, fit).size(1600, 900), (533, 300));
            assert_eq!(wish(1, 0, fit).size(1600, 9), (1, 1));
        }
    }

    #[test]
    fn two_sides_follow_the_choice() {
        assert_eq!(wish(400, 400, Fit::Inside).size(1600, 900), (400, 225));
        assert_eq!(wish(400, 400, Fit::Inside).size(900, 1600), (225, 400));
        assert_eq!(wish(400, 400, Fit::Inside).size(10, 10), (400, 400));
        assert_eq!(wish(400, 400, Fit::Fill).size(1600, 900), (400, 400));
        assert_eq!(wish(400, 100, Fit::Stretch).size(1600, 900), (400, 100));
    }

    #[test]
    fn only_a_filled_image_loses_its_edges() {
        // A red image with a green center.
        let image: DynamicImage = RgbImage::from_fn(90, 30, |x, _| {
            Rgb(if (30..60).contains(&x) {
                [0, 255, 0]
            } else {
                [255, 0, 0]
            })
        })
        .into();
        let filled = wish(30, 30, Fit::Fill).apply(image.clone()).unwrap();
        assert_eq!(filled.to_rgb8()[(0, 0)].0, [0, 255, 0]);
        let stretched = wish(30, 30, Fit::Stretch).apply(image).unwrap();
        assert_eq!(stretched.to_rgb8()[(0, 0)].0, [255, 0, 0]);
        assert_eq!(stretched.to_rgb8()[(15, 15)].0, [0, 255, 0]);
    }

    #[test]
    fn an_invisible_color_does_not_reach_the_edge() {
        // The transparent half is black, and the other half is white.
        let image = RgbaImage::from_fn(
            40,
            40,
            |x, _| {
                if x < 20 { Rgba([0; 4]) } else { Rgba([255; 4]) }
            },
        );
        let small = wish(9, 9, Fit::Inside).apply(image.into()).unwrap();
        for pixel in small.to_rgba8().pixels().filter(|pixel| pixel.0[3] > 8) {
            assert!(pixel.0[0] > 240, "{pixel:?}");
        }
    }

    #[test]
    fn deep_colors_stay() {
        let image = DynamicImage::new_rgb16(8, 8);
        let color = wish(4, 0, Fit::Inside).apply(image).unwrap().color();
        assert_eq!(color, image::ColorType::Rgb16);
    }
}
