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
/// The name of the property that contains the orientation.
const ORIENTATION: &str = "tiff:Orientation";
/// The orientation of pixels that need no rotation.
const UPRIGHT: &str = "1";
/// The text in front of the names that XMP data uses.
const NAMESPACE: &str = "xmlns:";
/// The names of the data about the gain map of an HDR photo.
const GAIN_MAP: &str = "http://ns.apple.com/HDRGainMap/";
/// The names that data about a gain map also uses: the frame of the data, and the type of
/// the pixels in the gain map.
const GAIN_MAP_COMPANIONS: [&str; 3] = [
    "adobe:ns:meta/",
    "http://www.w3.org/1999/02/22-rdf-syntax-ns#",
    "http://ns.apple.com/pixeldatainfo/1.0/",
];
/// The signature of a resource of Photoshop, and the number of the IPTC resource.
const RESOURCE: &[u8] = b"8BIM";
const IPTC_RESOURCE: [u8; 2] = [0x04, 0x04];

/// The XMP data of a file. A HEIC can contain a text for each of its images.
pub struct Xmp(Vec<String>);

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
        let mut xmp = Vec::new();
        if let Some(format) = format.filter(|_| has_decoder) {
            let mut reader = ImageReader::with_format(Cursor::new(content), format);
            reader.limits(Limits::no_limits());
            if let Ok(mut decoder) = reader.into_decoder() {
                xmp.extend(decoder.xmp_metadata().ok().flatten());
                let iptc = decoder.iptc_metadata().ok().flatten();
                texts.has_iptc = iptc.is_some_and(|data| {
                    // A PNG contains the data as a text with its own name.
                    format == ImageFormat::Png || has_iptc_resource(&data)
                });
            }
        } else {
            // HEIC, AVIF, and GIF files contain the data without a compression.
            let mut rest = content;
            while let Some(start) = memmem::find(rest, XMP_START)
                && let Some(length) = memmem::find(&rest[start..], XMP_END)
            {
                let end = start + length + XMP_END.len();
                xmp.push(rest[start..end].to_vec());
                rest = &rest[end..];
            }
        }
        let xmp = xmp.iter().filter(|data| !data.is_empty());
        let xmp = xmp.map(|data| String::from_utf8_lossy(data).into_owned());
        // The new file has no gain map.
        let xmp: Vec<_> = xmp.filter(|text| !describes_gain_map(text)).collect();
        texts.xmp = (!xmp.is_empty()).then_some(Xmp(xmp));
        texts
    }
}

impl Xmp {
    /// Returns whether the data contains the position of the camera.
    pub fn has_location(&self) -> bool {
        self.0.iter().any(|text| text.contains(LATITUDE))
    }

    /// Returns the data for a new file with upright pixels. Returns `None` if a part of the
    /// data is somewhere else, or if the data contains the old look of a changed image. The
    /// function also returns `None` for several texts, because only one of them describes
    /// the main image.
    pub fn for_upright_file(&self, changes_image: bool) -> Option<String> {
        let [text] = &self.0[..] else {
            return None;
        };
        if text.contains(SECOND_PART) || changes_image && text.contains(SMALL_IMAGE) {
            return None;
        }
        let mut new = text.clone();
        for (start, _) in text.match_indices(ORIENTATION) {
            let is_end = text[..start].ends_with('/');
            let place = start + ORIENTATION.len();
            if let Some(digit) = orientation_digit(&text[place..]).filter(|_| !is_end) {
                let digit = place + digit;
                new.replace_range(digit..=digit, UPRIGHT);
            }
        }
        Some(new)
    }
}

/// Returns the position of the number after the name of the orientation. The number has one
/// digit from 1 to 8. It is the value of an attribute, or the content of an element.
fn orientation_digit(text: &str) -> Option<usize> {
    let rest = text.trim_ascii_start();
    let rest = match rest.strip_prefix('=') {
        Some(value) => value.trim_ascii_start().strip_prefix(['"', '\''])?,
        None => rest.strip_prefix('>')?,
    };
    let rest = rest.trim_ascii_start();
    let is_digit = rest.starts_with(|digit: char| digit.is_ascii_digit());
    is_digit.then(|| text.len() - rest.len())
}

/// Returns whether XMP data describes only the gain map of an HDR photo.
fn describes_gain_map(text: &str) -> bool {
    let mut has_gain_map = false;
    let mut names = text.split(NAMESPACE).skip(1).map(|part| {
        // The name of the namespace is between quotation marks after the equals sign.
        let value = part.split_once('=')?.1.trim_ascii_start();
        let mark = value.chars().next().filter(|mark| "\"'".contains(*mark))?;
        value[1..].split_once(mark).map(|(name, _)| name)
    });
    let is_alone = names.all(|name| {
        has_gain_map |= name == Some(GAIN_MAP);
        name.is_some_and(|name| name == GAIN_MAP || GAIN_MAP_COMPANIONS.contains(&name))
    });
    has_gain_map && is_alone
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
        let upright = |text: &str| Xmp(vec![text.to_owned()]).for_upright_file(false);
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
        // XML allows both kinds of quotation marks, and spaces around the equals sign.
        for (text, expected) in [
            ("tiff:Orientation='6'", "tiff:Orientation='1'"),
            ("tiff:Orientation = \"6\"", "tiff:Orientation = \"1\""),
            ("tiff:Orientation\n=\t'8'", "tiff:Orientation\n=\t'1'"),
            ("<tiff:Orientation >\n6\n<", "<tiff:Orientation >\n1\n<"),
        ] {
            assert_eq!(upright(text).as_deref(), Some(expected));
        }
        for text in [
            "tiff:Orientation",
            "tiff:Orientation=6",
            "</tiff:Orientation> 6",
            "tiff:OrientationNote='6'",
            "tiff:Orientation='é'",
        ] {
            assert_eq!(upright(text).as_deref(), Some(text));
        }
        assert_eq!(upright("xmpNote:HasExtendedXMP=\"0\""), None);
    }

    #[test]
    fn a_changed_image_has_no_old_small_image() {
        let xmp = Xmp(vec!["<xmpGImg:image>AAAA</xmpGImg:image>".to_owned()]);
        assert!(xmp.for_upright_file(false).is_some());
        assert!(xmp.for_upright_file(true).is_none());
    }

    #[test]
    fn a_file_can_contain_several_texts() {
        let first = "<x:xmpmeta xmlns:x='adobe:ns:meta/'><r exif:GPSLatitude='1'/></x:xmpmeta>";
        let second = "<x:xmpmeta xmlns:x='adobe:ns:meta/'>2</x:xmpmeta>";
        let read = |parts: &[&str]| Texts::read(parts.concat().as_bytes(), None).xmp;
        assert!(read(&["GIF", "<x:xmpmeta"]).is_none());
        let one = read(&["GIF", first, "<x:xmpmeta"]).unwrap();
        assert_eq!(one.for_upright_file(true).as_deref(), Some(first));
        let two = read(&["GIF", second, "\0", first]).unwrap();
        assert_eq!(two.for_upright_file(false), None);
        assert!(two.has_location());
    }

    #[test]
    fn a_text_about_a_gain_map_does_not_count() {
        let xmp =
            |names: &str| format!("<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"{names}></x:xmpmeta>");
        let map = " xmlns:HDRGainMap=\"http://ns.apple.com/HDRGainMap/\"";
        let pixels = " xmlns:apdi = 'http://ns.apple.com/pixeldatainfo/1.0/'";
        let rights = " xmlns:dc='http://purl.org/dc/elements/1.1/'";
        let count = |texts: &[String]| {
            let xmp = Texts::read(texts.concat().as_bytes(), None).xmp;
            xmp.map_or(0, |xmp| xmp.0.len())
        };
        let alone = xmp(&[map, pixels].concat());
        assert_eq!(count(std::slice::from_ref(&alone)), 0);
        assert_eq!(count(&[alone, xmp(rights)]), 1);
        assert_eq!(count(&[xmp(map), xmp("")]), 1);
        // The text also describes something else.
        assert_eq!(count(&[xmp(&[map, rights].concat()), xmp(rights)]), 2);
        assert_eq!(count(&[xmp(pixels)]), 1);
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
