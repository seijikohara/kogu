//! Writes rows as a sequence of mappings in YAML.

use std::fmt::Write as _;

use super::{Form, quote};
use crate::grid::{Cell, Grid};

/// Words that YAML 1.1 or YAML 1.2 reads as another type than a text.
const TYPED_WORDS: [&str; 11] = [
    "true", "false", "yes", "no", "on", "off", "null", "y", "n", "nan", "inf",
];

pub(super) struct Yaml {
    keys: Vec<String>,
}

impl Yaml {
    pub fn new(grid: &Grid) -> Self {
        let keys = grid.names.iter().map(|name| scalar(name));
        Self {
            keys: keys.collect(),
        }
    }
}

impl Form for Yaml {
    fn start(&mut self, _: &mut String, _: &Grid) {}

    fn row(&mut self, text: &mut String, _: usize, row: &[Cell]) {
        for (index, (key, cell)) in self.keys.iter().zip(row).enumerate() {
            text.push_str(if index > 0 { "  " } else { "- " });
            text.push_str(key);
            text.push_str(": ");
            match cell {
                Cell::Missing => text.push_str("null"),
                Cell::Text(value) => text.push_str(&scalar(value)),
                // YAML reads JSON as a value in one line.
                _ => text.push_str(cell.as_str()),
            }
            text.push('\n');
        }
    }

    fn end(&mut self, text: &mut String, rows: usize) {
        if rows == 0 {
            text.push_str("[]\n");
        }
    }
}

/// Returns a text without quotation marks only if no version of YAML reads it in a
/// different way.
fn scalar(text: &str) -> String {
    let is_letter = |c: char| c.is_alphabetic() || c == '_';
    let is_plain = text.starts_with(is_letter)
        && !text.ends_with(' ')
        && text
            .chars()
            .all(|c| is_letter(c) || c.is_ascii_digit() || " .-/@+()".contains(c))
        && !TYPED_WORDS
            .iter()
            .any(|word| text.eq_ignore_ascii_case(word));
    if is_plain {
        return text.to_owned();
    }
    // The strings of JSON are valid in YAML, except for some invisible characters.
    let mut quoted = String::new();
    for character in quote(text).chars() {
        match character {
            '\u{7f}'..='\u{9f}' | '\u{2028}' | '\u{2029}' | '\u{feff}' => {
                let _ = write!(quoted, "\\u{:04x}", u32::from(character));
            }
            _ => quoted.push(character),
        }
    }
    quoted
}
