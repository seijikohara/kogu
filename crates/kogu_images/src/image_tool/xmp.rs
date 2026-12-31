//! The XMP and the IPTC data of a file. They contain texts such as the author, the
//! copyright, and the description.

use std::io::Cursor;

use image::{ImageDecoder as _, ImageFormat, ImageReader, Limits};
use memchr::memmem;

/// The first and the last bytes of XMP data in each format.
const XMP_START: &[u8] = b"<x:xmpmeta";
const XMP_END: &[u8] = b"</x:xmpmeta>";
/// The name of the property that connects XMP data with a second part of a JPEG.
const SECOND_PART: &str = "HasExtendedXMP";
/// The name of the property that contains a small image.
const SMALL_IMAGE: &str = "GImg:image";
/// The name of the property that contains the position of the camera.
const LATITUDE: &str = "GPSLatitude";
/// The text in front of the number of the orientation, as an attribute and as an element.
const ORIENTATIONS: [&str; 2] = ["tiff:Orientation=\"", "<tiff:Orientation>"];
/// The orientation of pixels that need no rotation.
const UPRIGHT: &str = "1";
/// The signature of a resource of Photoshop, and the number of the IPTC resource.
const RESOURCE: &[u8] = b"8BIM";
const IPTC_RESOURCE: [u8; 2] = [0x04, 0x04];

/// The XMP data of a file.
pub struct Xmp(String);

/// The texts of a file.
#[derive(Default)]
pub struct Texts {
    pub xmp: Option<Xmp>,
    pub has_iptc: bool,
}

impl Texts {
    /// Reads the texts. Damaged data counts as missing.
    pub fn read(content: &[u8], format: Option<ImageFormat>) -> Self {
        let mut texts = Self::default();
        let has_decoder = matches!(
            format,
            Some(ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::Tiff | ImageFormat::WebP)
        );
        let mut xmp = None;
        if let Some(format) = format.filter(|_| has_decoder) {
            let mut reader = ImageReader::with_format(Cursor::new(content), format);
            reader.limits(Limits::no_limits());
            if let Ok(mut decoder) = reader.into_decoder() {
                xmp = decoder.xmp_metadata().ok().flatten();
                let iptc = decoder.iptc_metadata().ok().flatten();
                texts.has_iptc = iptc.is_some_and(|data| {
                    // A PNG contains the data as a text with its own name.
                    format == ImageFormat::Png || has_iptc_resource(&data)
                });
            }
        } else if let Some(start) = memmem::find(content, XMP_START) {
            // HEIC, AVIF, and GIF files contain the data without a compression.
            let data = &content[start..];
            let end = memmem::find(data, XMP_END).map(|end| end + XMP_END.len());
            xmp = end.map(|end| data[..end].to_vec());
        }
        let text = xmp.filter(|data| !data.is_empty());
        texts.xmp = text.map(|data| Xmp(String::from_utf8_lossy(&data).into_owned()));
        texts
    }
}

impl Xmp {
    /// Returns whether the data contains the position of the camera.
    pub fn has_location(&self) -> bool {
        self.0.contains(LATITUDE)
    }

    /// Returns the data for a new file with upright pixels. Returns `None` if a part of the
    /// data is somewhere else, or if the data contains the old look of a changed image.
    pub fn for_upright_file(&self, changes_image: bool) -> Option<String> {
        if self.0.contains(SECOND_PART) || changes_image && self.0.contains(SMALL_IMAGE) {
            return None;
        }
        let mut text = self.0.clone();
        for start in ORIENTATIONS {
            let places: Vec<_> = text
                .match_indices(start)
                .map(|(place, _)| place + start.len())
                .collect();
            for place in places {
                // The number has one digit from 1 to 8.
                if text[place..].starts_with(|digit: char| digit.is_ascii_digit()) {
                    text.replace_range(place..=place, UPRIGHT);
                }
            }
        }
        Some(text)
    }
}

/// Returns whether the resources of Photoshop contain IPTC data. Many apps write an empty
/// resource.
fn has_iptc_resource(resources: &[u8]) -> bool {
    let mut rest = resources;
    // A resource has a number, a name with its length, and a content with its length. The
    // name with its length, and the content, have an even number of bytes.
    while let Some(resource) = rest.strip_prefix(RESOURCE) {
        let Some((number, named)) = resource.split_first_chunk::<2>() else {
            return false;
        };
        let name = usize::from(named.first().copied().unwrap_or(0)) + 1;
        let Some(length) = named
            .get(name.next_multiple_of(2)..)
            .and_then(<[u8]>::split_first_chunk::<4>)
        else {
            return false;
        };
        let (length, content) = (u32::from_be_bytes(*length.0), length.1);
        if *number == IPTC_RESOURCE && length > 0 {
            return true;
        }
        let length = usize::try_from(length).unwrap_or(usize::MAX);
        let length = length.checked_next_multiple_of(2).unwrap_or(usize::MAX);
        rest = content.get(length..).unwrap_or_default();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_new_data_has_no_rotation() {
        let upright = |text: &str| Xmp(text.to_owned()).for_upright_file(false);
        assert_eq!(
            upright("<a tiff:Orientation=\"6\"/>").as_deref(),
            Some("<a tiff:Orientation=\"1\"/>")
        );
        assert_eq!(
            upright("<tiff:Orientation>8</tiff:Orientation>").as_deref(),
            Some("<tiff:Orientation>1</tiff:Orientation>")
        );
        assert_eq!(
            upright("tiff:Orientation=\"").as_deref(),
            Some("tiff:Orientation=\"")
        );
        assert_eq!(upright("xmpNote:HasExtendedXMP=\"0\""), None);
    }

    #[test]
    fn a_changed_image_has_no_old_small_image() {
        let xmp = Xmp("<xmpGImg:image>AAAA</xmpGImg:image>".to_owned());
        assert!(xmp.for_upright_file(false).is_some());
        assert!(xmp.for_upright_file(true).is_none());
    }

    #[test]
    fn an_empty_resource_has_no_iptc_data() {
        // The file format specification of Photoshop describes the resources.
        let empty = b"8BIM\x04\x04\0\0\0\0\0\0";
        let other = b"8BIM\x04\x25\x03abc\0\0\0\x03xyz\0";
        let full = b"8BIM\x04\x04\0\0\0\0\0\x02\x1c\x02";
        assert!(!has_iptc_resource(empty));
        assert!(!has_iptc_resource(&[&empty[..], other].concat()));
        let all = [&empty[..], other, full].concat();
        assert!(has_iptc_resource(&all));
        for length in 0..all.len() - 2 {
            let _ = has_iptc_resource(&all[..length]);
        }
        assert!(!has_iptc_resource(b""));
    }
}
