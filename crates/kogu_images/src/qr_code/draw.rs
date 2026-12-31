//! QR codes as pixels and as shapes.

use image::{Rgb, RgbImage};
use kogu_tool::{Problem, format};
use qrcode::{Color, EcLevel, QrCode, Version, bits::Bits};

use crate::png_file::{self, Extras};

/// The highest version. It has 177 × 177 modules.
const VERSIONS: i16 = 40;
/// The bits before the data of a code with one text: the type with 4 bits, and the length
/// with 16 bits.
const START_BITS: usize = 20;

/// A color without transparency.
pub type Rgb8 = [u8; 3];

/// A code without its border.
pub struct Code {
    modules: Vec<bool>,
    pub side: usize,
    pub version: i16,
    /// The bits of the content, and the bits that the version can contain.
    pub used_bits: usize,
    pub capacity_bits: usize,
}

/// How to draw a code.
#[derive(Clone, Copy)]
pub struct Look {
    /// The side of the image in pixels.
    pub size: u32,
    /// The border in modules.
    pub margin: u32,
    pub foreground: Rgb8,
    pub background: Rgb8,
}

impl Code {
    /// Creates the smallest code for a text.
    ///
    /// # Errors
    ///
    /// Returns a problem if the text is too long.
    pub fn new(text: &str, level: EcLevel) -> Result<Self, Problem> {
        for number in 1..=VERSIONS {
            let mut bits = Bits::new(Version::Normal(number));
            let is_written = if text.is_ascii() {
                bits.push_optimal_data(text.as_bytes())
            } else {
                // The other function can treat the bytes of UTF-8 as Shift_JIS.
                bits.push_byte_data(text.as_bytes())
            };
            let (used_bits, Ok(capacity_bits)) = (bits.len(), bits.max_len(level)) else {
                continue;
            };
            if is_written.is_err() || used_bits > capacity_bits {
                continue;
            }
            let code = bits
                .push_terminator(level)
                .and_then(|()| QrCode::with_bits(bits, level));
            let Ok(code) = code else {
                continue;
            };
            return Ok(Self {
                side: code.width(),
                version: number,
                used_bits,
                capacity_bits,
                modules: code
                    .into_colors()
                    .into_iter()
                    .map(|color| color == Color::Dark)
                    .collect(),
            });
        }
        let limit = Bits::new(Version::Normal(VERSIONS))
            .max_len(level)
            .unwrap_or(0);
        let limit = limit.saturating_sub(START_BITS) / 8;
        Err(Problem::new(format!(
            "The content has {}. A QR code with the selected correction contains {} or fewer.",
            format::count(text.len(), "byte"),
            format::count(limit, "byte")
        ))
        .hint("Shorten the content, or select a lower correction."))
    }

    fn is_dark(&self, x: usize, y: usize) -> bool {
        x < self.side
            && self
                .modules
                .get(y * self.side + x)
                .copied()
                .unwrap_or(false)
    }

    /// Returns the number of modules of a side with its border.
    fn full_side(&self, margin: u32) -> u32 {
        u32::try_from(self.side).unwrap_or(0) + 2 * margin
    }

    /// Returns the side of a module in pixels. It is a whole number, because a reader needs
    /// sharp edges.
    pub fn module_size(&self, look: Look) -> u32 {
        (look.size / self.full_side(look.margin)).max(1)
    }

    /// Returns the side of the image in pixels. A small image grows to one pixel per module.
    pub fn image_size(&self, look: Look) -> u32 {
        look.size.max(self.full_side(look.margin))
    }

    /// Draws a PNG. The border takes the pixels that remain.
    pub fn png(&self, look: Look) -> Option<Vec<u8>> {
        let (module, size) = (self.module_size(look), self.image_size(look));
        let start = (size - self.full_side(0) * module) / 2;
        let position = |pixel: u32| Some((pixel.checked_sub(start)? / module) as usize);
        let image = RgbImage::from_fn(size, size, |x, y| {
            let is_dark = match (position(x), position(y)) {
                (Some(x), Some(y)) => self.is_dark(x, y),
                _ => false,
            };
            Rgb(if is_dark {
                look.foreground
            } else {
                look.background
            })
        });
        png_file::write(&image.into(), Extras::default()).ok()
    }

    /// Draws an SVG. One unit is a module.
    pub fn svg(&self, look: Look) -> String {
        let mut shapes = String::new();
        for y in 0..self.side {
            let mut x = 0;
            while x < self.side {
                let length = (x..self.side).take_while(|x| self.is_dark(*x, y)).count();
                if length > 0 {
                    let (left, top) = (x + look.margin as usize, y + look.margin as usize);
                    shapes.push_str(&format!("M{left} {top}h{length}v1h-{length}z"));
                }
                x += length.max(1);
            }
        }
        let (side, size) = (self.full_side(look.margin), look.size);
        let (foreground, background) = (hex(look.foreground), hex(look.background));
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{size}\" height=\"{size}\" \
             viewBox=\"0 0 {side} {side}\" shape-rendering=\"crispEdges\">\n\
             <rect width=\"{side}\" height=\"{side}\" fill=\"{background}\"/>\n\
             <path fill=\"{foreground}\" d=\"{shapes}\"/>\n</svg>\n"
        )
    }
}

fn hex([red, green, blue]: Rgb8) -> String {
    format!("#{red:02x}{green:02x}{blue:02x}")
}

/// Reads a color such as `#1A2B3C` or `#ABC`.
///
/// # Errors
///
/// Returns a problem that names the field.
pub fn parse_color(text: &str, field: &'static str) -> Result<Rgb8, Problem> {
    let digits = text.trim();
    let digits = digits.strip_prefix('#').unwrap_or(digits);
    let numbers: Option<Vec<u8>> = digits
        .chars()
        .map(|digit| u8::try_from(digit.to_digit(16)?).ok())
        .collect();
    match numbers.as_deref() {
        Some([red, green, blue]) => Ok([red * 17, green * 17, blue * 17]),
        Some([r1, r2, g1, g2, b1, b2]) => Ok([r1 * 16 + r2, g1 * 16 + g2, b1 * 16 + b2]),
        _ => Err(
            Problem::new(format!("\u{201c}{text}\u{201d} is not a color."))
                .hint("Enter six hexadecimal digits, such as #1A2B3C.")
                .in_field(field),
        ),
    }
}

/// Returns the brightness of a color from 0 to 1, as WCAG 2 defines it.
pub fn luminance(color: Rgb8) -> f64 {
    let [red, green, blue] = color.map(|value| {
        let value = f64::from(value) / 255.;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * red + 0.7152 * green + 0.0722 * blue
}

/// Returns the contrast of two colors from 1 to 21, as WCAG 2 defines it.
pub fn contrast(left: Rgb8, right: Rgb8) -> f64 {
    let (left, right) = (luminance(left), luminance(right));
    (left.max(right) + 0.05) / (left.min(right) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOK: Look = Look {
        size: 100,
        margin: 4,
        foreground: [0; 3],
        background: [255; 3],
    };

    #[test]
    fn the_smallest_version_contains_the_text() {
        // The capacities are from table 7 of ISO/IEC 18004.
        for (level, numeric, letters, bytes) in [
            (EcLevel::L, 41, 25, 17),
            (EcLevel::M, 34, 20, 14),
            (EcLevel::Q, 27, 16, 11),
            (EcLevel::H, 17, 10, 7),
        ] {
            let version = |text: String| Code::new(&text, level).unwrap().version;
            assert_eq!(version("1".repeat(numeric)), 1);
            assert_eq!(version("1".repeat(numeric + 1)), 2);
            assert_eq!(version("A".repeat(letters)), 1);
            assert_eq!(version("A".repeat(letters + 1)), 2);
            assert_eq!(version("a".repeat(bytes)), 1);
            assert_eq!(version("a".repeat(bytes + 1)), 2);
        }
        for (level, bytes) in [
            (EcLevel::L, 2953),
            (EcLevel::M, 2331),
            (EcLevel::Q, 1663),
            (EcLevel::H, 1273),
        ] {
            let code = Code::new(&"a".repeat(bytes), level).unwrap();
            assert_eq!((code.version, code.side), (40, 177));
            let problem = Code::new(&"a".repeat(bytes + 1), level).err().unwrap();
            let limit = format::number(bytes as u64);
            assert!(problem.message.contains(&format!("contains {limit} bytes")));
        }
    }

    #[test]
    fn the_image_has_the_exact_size() {
        let code = Code::new("a", EcLevel::M).unwrap();
        let image = |look: Look| {
            let file = code.png(look).unwrap();
            image::load_from_memory(&file).unwrap().into_rgb8()
        };
        let drawn = image(LOOK);
        // 21 modules and 8 modules of the border fit three times into 100 pixels.
        assert_eq!(code.module_size(LOOK), 3);
        assert_eq!(drawn.dimensions(), (100, 100));
        // The code is in the center: (100 - 21 * 3) / 2 = 18.
        assert_eq!(drawn[(17, 17)].0, [255; 3]);
        assert_eq!(drawn[(18, 18)].0, [0; 3]);
        assert_eq!(drawn[(21, 21)].0, [255; 3]);
        let small = Look { size: 10, ..LOOK };
        assert_eq!(image(small).dimensions(), (29, 29));
    }

    #[test]
    fn the_shapes_are_equal_to_the_pixels() {
        let code = Code::new("https://example.com", EcLevel::M).unwrap();
        let look = Look {
            foreground: [0x1a, 0x2b, 0x3c],
            ..LOOK
        };
        let svg = code.svg(look);
        assert!(svg.contains("fill=\"#1a2b3c\"") && svg.contains("fill=\"#ffffff\""));
        assert!(svg.contains("viewBox=\"0 0 33 33\""), "{svg}");
        let path = svg.split("d=\"").nth(1).unwrap().split('"').next().unwrap();
        let mut dark = 0;
        for shape in path.split('M').skip(1) {
            let (position, rest) = shape.split_once('h').unwrap();
            let (x, y) = position.split_once(' ').unwrap();
            let (x, y): (usize, usize) = (x.parse().unwrap(), y.parse().unwrap());
            let length: usize = rest.split_once('v').unwrap().0.parse().unwrap();
            for x in x..x + length {
                assert!(code.is_dark(x - 4, y - 4));
                dark += 1;
            }
        }
        assert_eq!(dark, code.modules.iter().filter(|module| **module).count());
    }

    #[test]
    fn reads_colors() {
        assert_eq!(parse_color("#1A2b3C", "a").unwrap(), [0x1a, 0x2b, 0x3c]);
        assert_eq!(parse_color(" fff ", "a").unwrap(), [255; 3]);
        for text in [
            "",
            "#",
            "#12",
            "#12345",
            "#1234567",
            "red",
            "#ggg",
            "#値値値",
        ] {
            let problem = parse_color(text, "foreground").unwrap_err();
            assert_eq!(problem.field, Some("foreground"), "{text}");
        }
    }

    #[test]
    fn calculates_the_contrast() {
        // The values are from the WCAG 2 documentation and from its example #767676.
        assert!((contrast([0; 3], [255; 3]) - 21.).abs() < 0.001);
        assert!((contrast([0x76; 3], [255; 3]) - 4.54).abs() < 0.01);
        assert!((contrast([9; 3], [9; 3]) - 1.).abs() < 0.001);
    }
}
