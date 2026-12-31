//! The information that a camera or an app writes next to the pixels.

use std::io::Cursor;

use exif::{Exif, Field, In, Reader, Tag, Value};
use image::metadata::Orientation;
use kogu_tool::{Cell, Column, Table, Tone};

use super::{preview, write::EXIF_LIMIT};

/// The longest value in the table, in characters. A maker can store large blocks.
const VALUE_LIMIT: usize = 200;
/// Names that differ from the words of the tag.
const NAMES: &[(Tag, &str)] = &[
    (Tag::Make, "Camera maker"),
    (Tag::Model, "Camera model"),
    (Tag::DateTimeOriginal, "Taken"),
    (Tag::DateTime, "Changed"),
    (Tag::DateTimeDigitized, "Digitized"),
    (Tag::FNumber, "Aperture"),
    (Tag::ExposureTime, "Exposure time"),
    (Tag::PhotographicSensitivity, "ISO"),
    (Tag::FocalLengthIn35mmFilm, "Focal length for 35 mm film"),
    (Tag::PixelXDimension, "Original width"),
    (Tag::PixelYDimension, "Original height"),
];
/// Tags that only describe the structure of the data, or that are part of the location.
const HIDDEN: &[Tag] = &[
    Tag::ExifVersion,
    Tag::FlashpixVersion,
    Tag::GPSVersionID,
    Tag::ComponentsConfiguration,
    Tag::MakerNote,
    Tag::Orientation,
    Tag::XResolution,
    Tag::YResolution,
    Tag::ResolutionUnit,
    Tag::YCbCrPositioning,
    Tag::ColorSpace,
    Tag::GPSLatitude,
    Tag::GPSLatitudeRef,
    Tag::GPSLongitude,
    Tag::GPSLongitudeRef,
];

/// The Exif data of a file.
pub struct Camera(Exif);

impl Camera {
    /// Reads the data of a file.
    pub fn read(content: &[u8]) -> Option<Self> {
        let exif = parsed(|reader| reader.read_from_container(&mut Cursor::new(content)))?;
        let is_empty = exif.fields().next().is_none();
        (!is_empty).then_some(Self(exif))
    }

    /// Returns the latitude and the longitude in degrees.
    pub fn location(&self) -> Option<(f64, f64)> {
        let coordinate = |tag, reference, negative: u8, limit: f64| {
            let Value::Rational(parts) = &self.field(tag)?.value else {
                return None;
            };
            // The values are degrees, minutes, and seconds.
            let units = [1., 60., 3600.];
            let degrees: f64 = parts
                .iter()
                .zip(units)
                .map(|(part, unit)| part.to_f64() / unit)
                .sum();
            let is_negative = matches!(
                self.field(reference).map(|field| &field.value),
                Some(Value::Ascii(texts)) if texts.first().and_then(|text| text.first()) == Some(&negative)
            );
            let is_valid = !parts.is_empty() && degrees.is_finite() && degrees <= limit;
            is_valid.then_some(if is_negative { -degrees } else { degrees })
        };
        Some((
            coordinate(Tag::GPSLatitude, Tag::GPSLatitudeRef, b'S', 90.)?,
            coordinate(Tag::GPSLongitude, Tag::GPSLongitudeRef, b'W', 180.)?,
        ))
    }

    fn field(&self, tag: Tag) -> Option<&Field> {
        self.0.get_field(tag, In::PRIMARY)
    }

    /// Returns the data for a new file with upright pixels. A changed image has another look
    /// than the small preview in the data, so the preview disappears. Returns `None` if the
    /// data is too long for a JPEG, or if its structure is damaged.
    pub fn for_upright_file(&self, changes_image: bool) -> Option<Vec<u8>> {
        let mut data = self.0.buf().to_vec();
        if changes_image {
            preview::remove(&mut data)?;
            // Damaged data can have a preview that covers other values.
            let new = parsed(|reader| reader.read_raw(data.clone()))?;
            let values = |fields: &mut dyn Iterator<Item = &Field>| {
                let fields = fields.filter(|field| field.ifd_num == In::PRIMARY);
                fields
                    .map(|field| (field.tag, format!("{:?}", field.value)))
                    .collect::<Vec<_>>()
            };
            if values(&mut new.fields()) != values(&mut self.0.fields()) {
                return None;
            }
        }
        if data.len() > EXIF_LIMIT {
            return None;
        }
        let _ = Orientation::remove_from_exif_chunk(&mut data);
        Some(data)
    }

    /// Returns all values that a person can read.
    pub fn table(&self) -> Option<Table> {
        let mut rows = Vec::new();
        if let Some((latitude, longitude)) = self.location() {
            let text = format!("{latitude:.5}, {longitude:.5}");
            rows.push(vec![
                "Location".into(),
                Cell::from(text).tone(Tone::Caution),
            ]);
        }
        for field in self.0.fields() {
            // The other directory describes the small preview in the file.
            if field.ifd_num != In::PRIMARY || HIDDEN.contains(&field.tag) {
                continue;
            }
            let value = value(field, &self.0);
            if !value.is_empty() {
                rows.push(vec![name(field.tag).into(), value.into()]);
            }
        }
        (!rows.is_empty()).then(|| Table {
            title: "Information in the original".to_owned(),
            columns: vec![Column::new("Name"), Column::new("Value")],
            rows,
        })
    }
}

/// Reads the data. Damaged entries do not prevent the result.
fn parsed(read: impl FnOnce(&Reader) -> Result<Exif, exif::Error>) -> Option<Exif> {
    let mut reader = Reader::new();
    reader.continue_on_error(true);
    let result = read(&reader);
    result
        .or_else(|error| error.distill_partial_result(|_| {}))
        .ok()
}

fn value(field: &Field, exif: &Exif) -> String {
    let text = match &field.value {
        // The library puts quotation marks around a text.
        Value::Ascii(texts) => {
            let texts = texts.iter().map(|text| String::from_utf8_lossy(text));
            texts.collect::<Vec<_>>().join(", ")
        }
        _ => field.display_value().with_unit(exif).to_string(),
    };
    let text = text.trim_matches(['\0', ' ']);
    match text.char_indices().nth(VALUE_LIMIT) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

/// Returns the name of a tag, such as `White balance` for `WhiteBalance`.
fn name(tag: Tag) -> String {
    if let Some((_, name)) = NAMES.iter().find(|(known, _)| *known == tag) {
        return (*name).to_owned();
    }
    let tag = tag.to_string();
    let letters: Vec<char> = tag.chars().collect();
    let mut name = String::new();
    for (index, letter) in letters.iter().enumerate() {
        let after_small = index > 0 && letters[index - 1].is_lowercase();
        let before_small = letters
            .get(index + 1)
            .is_some_and(|next| next.is_lowercase());
        if index > 0 && letter.is_uppercase() && (after_small || before_small) {
            name.push(' ');
            // An abbreviation such as GPS keeps its uppercase letters.
            if before_small {
                name.extend(letter.to_lowercase());
                continue;
            }
        }
        name.push(*letter);
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    const JPEG: &[u8] = include_bytes!("../../testdata/camera.jpg");
    const HEIC: &[u8] = include_bytes!("../../testdata/camera.heic");

    #[test]
    fn reads_the_information_of_a_photo() {
        for content in [JPEG, HEIC] {
            let camera = Camera::read(content).unwrap();
            assert_eq!(camera.location(), Some((35.5, 139.25)));
            let table = camera.table().unwrap();
            let value = |name: &str| {
                let row = table.rows.iter().find(|row| row[0].text == name);
                row.map(|row| row[1].text.as_str())
            };
            assert_eq!(value("Location"), Some("35.50000, 139.25000"));
            assert_eq!(value("Camera maker"), Some("Example"));
            assert_eq!(value("Camera model"), Some("Camera 1"));
            assert_eq!(value("Taken"), Some("2026:01:02 03:04:05"));
            assert_eq!(value("Aperture"), Some("f/2.8"));
        }
    }

    #[test]
    fn the_new_data_has_no_rotation() {
        let camera = Camera::read(JPEG).unwrap();
        let old = Orientation::from_exif_chunk(camera.0.buf());
        assert_eq!(old, Some(Orientation::Rotate90));
        let data = camera.for_upright_file(false).unwrap();
        let new = Orientation::from_exif_chunk(&data);
        assert_eq!(new, Some(Orientation::NoTransforms));
    }

    /// Returns the data of the photo with a second directory and with a small JPEG.
    fn data_with_preview() -> Vec<u8> {
        let mut data = Camera::read(JPEG).unwrap().0.buf().to_vec();
        // The first directory has 5 entries with 12 bytes, and it starts at byte 8.
        let start = data.len() as u32;
        data[70..74].copy_from_slice(&start.to_be_bytes());
        data.extend([0, 2]);
        // The tags 513 and 514 of the TIFF specification: the position and the length.
        for (tag, value) in [(513_u16, start + 30), (514, 8)] {
            data.extend(tag.to_be_bytes());
            data.extend([0, 4, 0, 0, 0, 1]);
            data.extend(value.to_be_bytes());
        }
        data.extend([0; 4]);
        data.extend(b"PREVIEW!");
        data
    }

    fn camera(data: Vec<u8>) -> Camera {
        Camera(Reader::new().read_raw(data).unwrap())
    }

    #[test]
    fn a_changed_image_has_no_old_preview() {
        let data = data_with_preview();
        let old = camera(data.clone());
        assert!(old.0.fields().any(|field| field.ifd_num == In::THUMBNAIL));
        assert_eq!(old.for_upright_file(false).unwrap().len(), data.len());
        let new = old.for_upright_file(true).unwrap();
        assert!(!new.windows(8).any(|part| part == b"PREVIEW!"));
        let new = camera(new);
        assert!(new.0.fields().all(|field| field.ifd_num == In::PRIMARY));
        assert_eq!(new.location(), Some((35.5, 139.25)));
    }

    #[test]
    fn a_preview_over_other_values_does_not_change_them() {
        let mut data = data_with_preview();
        // The preview starts at the first directory.
        let entry = data.len() - 8 - 4 - 24;
        data[entry + 8..entry + 12].copy_from_slice(&8_u32.to_be_bytes());
        assert!(camera(data).for_upright_file(true).is_none());
    }

    #[test]
    fn a_name_consists_of_words() {
        assert_eq!(name(Tag::WhiteBalance), "White balance");
        assert_eq!(name(Tag::GPSAltitude), "GPS altitude");
        assert_eq!(name(Tag::Software), "Software");
        assert_eq!(name(Tag::PhotographicSensitivity), "ISO");
    }

    #[test]
    fn a_file_without_information_has_no_table() {
        assert!(Camera::read(b"").is_none());
        assert!(Camera::read(b"no picture").is_none());
        assert!(Camera::read(&JPEG[..40]).is_none());
        for position in 0..JPEG.len() {
            let mut changed = JPEG.to_vec();
            changed[position] ^= 0xff;
            if let Some(camera) = Camera::read(&changed) {
                let _ = (
                    camera.table(),
                    camera.location(),
                    camera.for_upright_file(true),
                );
            }
        }
    }
}
