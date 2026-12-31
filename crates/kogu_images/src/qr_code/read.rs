//! The search for QR codes in an image.

use image::{DynamicImage, GrayImage, imageops};
use kogu_tool::{Control, Problem};
use rqrr::PreparedImage;

use crate::picture;

/// The longest sides of the searched images, in pixels. A large side finds small codes, and
/// a small side removes the noise of a photo.
const SIDES: [u32; 3] = [1_600, 800, 400];
/// The longest side for the start page. The search needs some milliseconds.
const QUICK_SIDE: u32 = 800;
/// An image with shorter sides can have one pixel per module, which is not sufficient.
const SMALL_SIDE: u32 = 250;
/// The enlargement of a small image.
const ENLARGEMENT: u32 = 4;
/// The white border of the enlarged image, in pixels. A cut image has no border.
const BORDER: u32 = 16;

/// A code in an image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub content: Vec<u8>,
    pub version: usize,
    /// The name of the correction.
    pub level: &'static str,
}

/// All codes in an image.
#[derive(Debug, Default)]
pub struct Search {
    pub codes: Vec<Found>,
    /// Whether a part of the image looks like a code, but is not readable.
    pub has_unreadable: bool,
}

impl Search {
    /// Searches in several sizes, for dark codes and for light codes.
    ///
    /// # Errors
    ///
    /// Returns a problem if the user canceled the tool.
    pub fn run(image: DynamicImage, control: &Control) -> Result<Self, Problem> {
        let gray = gray(image);
        let longest = gray.width().max(gray.height());
        let mut search = Self::default();
        let mut is_first = true;
        for side in SIDES {
            // A side above the size of the image has the same result as the next one.
            if !is_first && side >= longest {
                continue;
            }
            is_first = false;
            let mut resized = resize(&gray, side);
            control.check()?;
            search.add(&resized);
            control.check()?;
            imageops::invert(&mut resized);
            search.add(&resized);
        }
        // A smaller size can read a code that a larger size only sees.
        search.has_unreadable &= search.codes.is_empty();
        Ok(search)
    }

    /// Searches once. The result can miss a code.
    pub fn quick(image: DynamicImage) -> Self {
        let mut search = Self::default();
        search.add(&resize(&gray(image), QUICK_SIDE));
        search
    }

    fn add(&mut self, image: &GrayImage) {
        let (width, height) = (image.width() as usize, image.height() as usize);
        let pixels = image.as_raw();
        let mut prepared = PreparedImage::prepare_from_greyscale(width, height, |x, y| {
            pixels.get(y * width + x).copied().unwrap_or(u8::MAX)
        });
        for grid in prepared.detect_grids() {
            let mut content = Vec::new();
            let Ok(data) = grid.decode_to(&mut content) else {
                self.has_unreadable = true;
                continue;
            };
            let found = Found {
                content,
                version: data.version.0,
                // The order of the numbers is from ISO/IEC 18004.
                level: match data.ecc_level {
                    0 => "M",
                    1 => "L",
                    2 => "H",
                    _ => "Q",
                },
            };
            if !self.codes.contains(&found) {
                self.codes.push(found);
            }
        }
    }
}

fn gray(image: DynamicImage) -> GrayImage {
    if image.color().has_alpha() {
        // Many codes have a transparent background.
        picture::on_white(image).into_luma8()
    } else {
        image.into_luma8()
    }
}

/// Returns an image that is not larger than `side`. A very small image becomes larger.
fn resize(image: &GrayImage, side: u32) -> GrayImage {
    let (width, height) = image.dimensions();
    let longest = width.max(height);
    if longest <= SMALL_SIDE {
        let (width, height) = (width * ENLARGEMENT, height * ENLARGEMENT);
        let large = imageops::resize(image, width, height, imageops::FilterType::Nearest);
        let (width, height) = (width + 2 * BORDER, height + 2 * BORDER);
        let mut framed = GrayImage::from_pixel(width, height, image::Luma([u8::MAX]));
        imageops::replace(&mut framed, &large, i64::from(BORDER), i64::from(BORDER));
        return framed;
    }
    if longest <= side {
        return image.clone();
    }
    let scaled = |length: u32| {
        let scaled = u64::from(length) * u64::from(side) / u64::from(longest);
        u32::try_from(scaled).unwrap_or(side).max(1)
    };
    imageops::thumbnail(image, scaled(width), scaled(height))
}
