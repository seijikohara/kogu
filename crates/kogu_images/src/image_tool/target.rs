//! The formats that the tool writes.

use image::ImageFormat;
use kogu_tool::Choice;

/// Keeps the format of the file.
pub const KEEP: &str = "keep";
/// The values of the field with the format.
pub const CHOICES: &[Choice] = &[
    Choice::new(KEEP, "Keep"),
    Choice::new("png", "PNG"),
    Choice::new("jpeg", "JPEG"),
    Choice::new("webp", "WebP"),
    Choice::new("avif", "AVIF"),
    Choice::new("tiff", "TIFF"),
    Choice::new("gif", "GIF"),
    Choice::new("bmp", "BMP"),
    Choice::new("ico", "ICO"),
];

/// A format that the tool writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Png,
    Jpeg,
    WebP,
    Avif,
    Tiff,
    Gif,
    Bmp,
    Ico,
}

impl Target {
    /// Returns the format of a choice, or `None` for [`KEEP`].
    pub fn from_choice(id: &str) -> Option<Self> {
        Some(match id {
            "png" => Self::Png,
            "jpeg" => Self::Jpeg,
            "webp" => Self::WebP,
            "avif" => Self::Avif,
            "tiff" => Self::Tiff,
            "gif" => Self::Gif,
            "bmp" => Self::Bmp,
            "ico" => Self::Ico,
            _ => return None,
        })
    }

    /// Returns the format of a file, or `None` if the tool cannot write the format.
    pub fn from_source(known: Option<ImageFormat>, name: &str) -> Option<Self> {
        match known {
            Some(ImageFormat::Png) => Some(Self::Png),
            Some(ImageFormat::Jpeg) => Some(Self::Jpeg),
            Some(ImageFormat::WebP) => Some(Self::WebP),
            Some(ImageFormat::Tiff) => Some(Self::Tiff),
            Some(ImageFormat::Gif) => Some(Self::Gif),
            Some(ImageFormat::Bmp) => Some(Self::Bmp),
            Some(ImageFormat::Ico) => Some(Self::Ico),
            _ => (name == "AVIF").then_some(Self::Avif),
        }
    }

    /// Returns the name for the user.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
            Self::WebP => "WebP",
            Self::Avif => "AVIF",
            Self::Tiff => "TIFF",
            Self::Gif => "GIF",
            Self::Bmp => "BMP",
            Self::Ico => "ICO",
        }
    }

    /// Returns the extension of a new file.
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::WebP => "webp",
            Self::Avif => "avif",
            Self::Tiff => "tiff",
            Self::Gif => "gif",
            Self::Bmp => "bmp",
            Self::Ico => "ico",
        }
    }

    /// Returns whether a lower quality makes the file smaller.
    pub const fn has_quality(self) -> bool {
        matches!(self, Self::Jpeg | Self::WebP | Self::Avif)
    }

    /// Returns whether the file can contain an ICC profile. The colors for the other
    /// formats become sRGB.
    pub const fn keeps_profile(self) -> bool {
        matches!(self, Self::Png | Self::Jpeg | Self::WebP | Self::Tiff)
    }

    /// Returns whether the encoder writes Exif data.
    pub const fn keeps_metadata(self) -> bool {
        matches!(self, Self::Png | Self::Jpeg | Self::WebP | Self::Avif)
    }

    /// Returns whether the encoder writes XMP data. No encoder writes IPTC data.
    pub const fn keeps_xmp(self) -> bool {
        matches!(self, Self::Png | Self::WebP)
    }

    /// Returns whether the encoder writes animations.
    pub const fn can_move(self) -> bool {
        matches!(self, Self::Gif | Self::WebP)
    }

    /// Returns the length of the longest side, in pixels.
    pub const fn greatest_side(self) -> u32 {
        match self {
            Self::Jpeg | Self::Gif | Self::Avif => 65_535,
            Self::WebP => 16_383,
            Self::Ico => 256,
            Self::Png | Self::Tiff | Self::Bmp => i32::MAX as u32,
        }
    }
}
