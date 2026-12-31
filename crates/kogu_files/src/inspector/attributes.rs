//! The extended attributes of a file.

use std::{
    fs, io,
    path::Path,
    time::{Duration, SystemTime},
};

use kogu_tool::{Cell, Column, Table, format};
use plist::Value;

const QUARANTINE: &str = "com.apple.quarantine";
const ORIGIN: &str = "com.apple.metadata:kMDItemWhereFroms";
/// The resource fork can be as large as a file. macOS also shows it as a file.
const RESOURCE_FORK: &str = "com.apple.ResourceFork";
const RESOURCE_FORK_FILE: &str = "..namedfork/rsrc";
/// The start of a binary property list.
const PROPERTY_LIST: &[u8] = b"bplist00";
/// The number of characters of a value in the table.
const VALUE_SHOWN: usize = 200;
/// The number of bytes of a binary value in the table.
const BYTES_SHOWN: usize = 32;

/// The mark of a downloaded file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quarantine {
    /// The program that downloaded the file.
    pub program: String,
    /// The time of the download.
    pub time: Option<SystemTime>,
}

/// The extended attributes of a file.
#[derive(Clone, Debug, Default)]
pub struct Attributes {
    values: Vec<(String, u64, Vec<u8>)>,
}

impl Attributes {
    /// Reads all attributes.
    ///
    /// # Errors
    ///
    /// Returns an error if macOS does not permit it.
    pub fn read(path: &Path) -> io::Result<Self> {
        let mut values = Vec::new();
        for name in xattr::list(path)? {
            let name = name.to_string_lossy().into_owned();
            if name == RESOURCE_FORK {
                let size = fs::metadata(path.join(RESOURCE_FORK_FILE));
                values.push((name, size.map_or(0, |metadata| metadata.len()), Vec::new()));
            } else if let Some(value) = xattr::get(path, &name)? {
                values.push((name, value.len() as u64, value));
            }
        }
        values.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(Self { values })
    }

    fn value(&self, name: &str) -> Option<&[u8]> {
        let value = self.values.iter().find(|(other, ..)| other == name)?;
        Some(&value.2)
    }

    /// Returns the mark of a downloaded file. The value has the form
    /// `flags;time;program;identifier` with hexadecimal numbers.
    pub fn quarantine(&self) -> Option<Quarantine> {
        let value = std::str::from_utf8(self.value(QUARANTINE)?).ok()?;
        let mut parts = value.split(';').skip(1);
        let time = parts
            .next()
            .and_then(|time| u32::from_str_radix(time, 16).ok());
        let time = time.filter(|time| *time > 0);
        let program = parts.next().unwrap_or_default();
        Some(Quarantine {
            program: if program.is_empty() {
                "Unknown program".to_owned()
            } else {
                program.to_owned()
            },
            time: time.map(|time| SystemTime::UNIX_EPOCH + Duration::from_secs(time.into())),
        })
    }

    /// Returns the addresses of a downloaded file. The first one is the file, and the
    /// second one is the page with the link.
    pub fn origin(&self) -> Vec<String> {
        let list = self.value(ORIGIN).and_then(|value| texts(value));
        let list = list.unwrap_or_default().into_iter();
        list.filter(|address| !address.is_empty()).collect()
    }

    /// Returns the table of the attributes, or `None` for a file without one.
    pub fn table(&self) -> Option<Table> {
        let rows = self.values.iter().map(|(name, size, value)| {
            vec![
                Cell::from(name.as_str()),
                Cell::ordered(format::bytes(*size), *size as f64),
                Cell::from(describe(value)),
            ]
        });
        (!self.values.is_empty()).then(|| Table {
            title: "Extended attributes".to_owned(),
            columns: vec![
                Column::code("Name"),
                Column::number("Size"),
                Column::code("Value"),
            ],
            rows: rows.collect(),
        })
    }
}

/// Returns the texts of a binary property list with one text or with a list of texts.
fn texts(value: &[u8]) -> Option<Vec<String>> {
    if !value.starts_with(PROPERTY_LIST) {
        return None;
    }
    let text = |value: &Value| match value {
        Value::String(text) => Some(text.clone()),
        Value::Date(date) => Some(date.to_xml_format()),
        Value::Integer(number) => Some(number.to_string()),
        Value::Boolean(value) => Some(value.to_string()),
        _ => None,
    };
    match Value::from_reader(io::Cursor::new(value)).ok()? {
        Value::Array(values) => values.iter().map(text).collect(),
        value => Some(vec![text(&value)?]),
    }
}

/// Returns a short text for a value.
fn describe(value: &[u8]) -> String {
    let text = match texts(value) {
        Some(texts) => texts.join(", "),
        None => match std::str::from_utf8(value) {
            Ok(text) if !text.chars().any(|c| c.is_control() && !c.is_whitespace()) => {
                text.split_whitespace().collect::<Vec<_>>().join(" ")
            }
            _ => hexadecimal(value),
        },
    };
    match text.char_indices().nth(VALUE_SHOWN) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text,
    }
}

fn hexadecimal(value: &[u8]) -> String {
    let bytes = value.iter().take(BYTES_SHOWN);
    let mut text = bytes
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ");
    if value.len() > BYTES_SHOWN {
        text.push('…');
    }
    text
}
