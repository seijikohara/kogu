//! The text of a row, and the places of the bytes in the text.
//!
//! A row contains the position, the bytes as hexadecimal numbers, and the characters. The
//! font has equal widths, so the number of a character gives its place.

use std::{fmt::Write as _, ops::Range};

/// The numbers of bytes in a row of a wide and of a narrow view.
const WIDE: usize = 16;
const NARROW: usize = 8;
/// The bytes between two gaps in the numbers.
const GROUP: usize = 8;
/// The number of digits for positions below 4 GB.
const LEAST_DIGITS: usize = 8;
/// The number of spaces between the columns.
const GAP: usize = 2;
/// The characters of a byte: two digits and a space.
const HEX_WIDTH: usize = 3;
/// The sign for a byte without a visible ASCII character.
const HIDDEN: char = '·';

/// The column in which the user edits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    #[default]
    Hex,
    Text,
}

impl Side {
    pub fn other(self) -> Self {
        match self {
            Self::Hex => Self::Text,
            Self::Text => Self::Hex,
        }
    }
}

/// The places of the columns. The unit is characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Columns {
    digits: usize,
    /// The number of bytes in a row.
    bytes: usize,
}

impl Columns {
    /// Creates the places for positions up to `last` in a view with space for `width`
    /// characters.
    pub fn new(last: u64, width: usize) -> Self {
        let digits = last.checked_ilog(16).unwrap_or_default() as usize + 1;
        let digits = digits.max(LEAST_DIGITS);
        let of = |bytes| Self { digits, bytes };
        if of(WIDE).width() <= width {
            of(WIDE)
        } else {
            of(NARROW)
        }
    }

    /// Returns the number of bytes in a row.
    pub fn bytes(self) -> u64 {
        self.bytes as u64
    }

    fn hex_start(self) -> usize {
        self.digits + GAP
    }

    fn hex(self, index: usize) -> usize {
        self.hex_start() + index * HEX_WIDTH + index / GROUP
    }

    fn text_start(self) -> usize {
        self.hex(self.bytes - 1) + HEX_WIDTH - 1 + GAP
    }

    /// Returns the number of characters in a complete row.
    pub fn width(self) -> usize {
        self.text_start() + self.bytes
    }

    /// Returns the characters of the position.
    pub fn position(self) -> Range<usize> {
        0..self.digits
    }

    /// Writes a row. The part before the characters contains only ASCII.
    pub fn write(self, position: u64, bytes: &[u8]) -> String {
        let mut line = String::with_capacity(self.width() + bytes.len());
        // Writing to a string always succeeds.
        let _ = write!(line, "{position:0digits$x}", digits = self.digits);
        for (index, byte) in bytes.iter().enumerate() {
            let _ = write!(line, "{:1$}", "", self.hex(index) - line.len());
            let _ = write!(line, "{byte:02x}");
        }
        let _ = write!(line, "{:1$}", "", self.text_start() - line.len());
        line.extend(bytes.iter().map(|byte| character(*byte).unwrap_or(HIDDEN)));
        line
    }

    /// Returns the characters of some bytes of a row in a column.
    pub fn places(self, bytes: Range<usize>, side: Side) -> Range<usize> {
        if bytes.is_empty() {
            return 0..0;
        }
        match side {
            Side::Hex => self.hex(bytes.start)..self.hex(bytes.end - 1) + 2,
            Side::Text => self.text_start() + bytes.start..self.text_start() + bytes.end,
        }
    }

    /// Returns the part of a row from [`Columns::write`] for some bytes, in UTF-8 bytes.
    pub fn part(self, line: &str, bytes: Range<usize>, side: Side) -> Range<usize> {
        let places = self.places(bytes, side);
        let start = self.text_start();
        let at = |place: usize| {
            let Some(index) = place.checked_sub(start) else {
                return place;
            };
            let mut characters = line[start..].char_indices();
            let place = characters.nth(index).map(|(place, _)| start + place);
            place.unwrap_or(line.len())
        };
        at(places.start)..at(places.end)
    }

    /// Returns the column and the byte at a place in the row.
    pub fn hit(self, place: f32) -> (Side, usize) {
        // The middle of the gap separates the columns.
        let text = self.text_start() as f32;
        if place >= text - GAP as f32 / 2. {
            let index = (place - text).max(0.) as usize;
            return (Side::Text, index.min(self.bytes - 1));
        }
        // Half a space belongs to each neighbor.
        let is_before = |index: &usize| place >= self.hex(*index) as f32 - 0.5;
        let index = (0..self.bytes).rev().find(is_before).unwrap_or_default();
        (Side::Hex, index)
    }
}

/// Returns the visible ASCII character of a byte.
fn character(byte: u8) -> Option<char> {
    (byte == b' ' || byte.is_ascii_graphic()).then(|| char::from(byte))
}

/// Returns the runs of bytes without a visible character.
pub fn hidden_bytes(bytes: &[u8]) -> impl Iterator<Item = Range<usize>> {
    let mut start = 0;
    bytes
        .chunk_by(|a, b| character(*a).is_some() == character(*b).is_some())
        .filter_map(move |run| {
            let range = start..start + run.len();
            start = range.end;
            character(run[0]).is_none().then_some(range)
        })
}

/// Writes bytes as hexadecimal numbers with spaces between them.
pub fn write_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * HEX_WIDTH);
    for (index, byte) in bytes.iter().enumerate() {
        if index > 0 {
            text.push(' ');
        }
        text.push(char::from(DIGITS[usize::from(byte >> 4)]));
        text.push(char::from(DIGITS[usize::from(byte & 0xf)]));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const BYTES: &[u8] = b"Hello, world!\n\0\xff";

    #[test]
    fn a_wide_row_has_16_bytes_and_a_gap() {
        let columns = Columns::new(0x20, 200);
        assert_eq!(columns.bytes(), 16);
        let text = columns.write(0x10, BYTES);
        let numbers = "48 65 6c 6c 6f 2c 20 77  6f 72 6c 64 21 0a 00 ff";
        assert_eq!(text, format!("00000010  {numbers}  Hello, world!···"));
        assert_eq!(text.chars().count(), columns.width());
        assert_eq!(&text[columns.position()], "00000010");
        // The characters of a short row have the same place.
        let short = columns.write(0x20, b"Hi");
        assert_eq!(short.find("Hi"), text.find("Hello"));
    }

    #[test]
    fn a_narrow_row_has_8_bytes() {
        let columns = Columns::new(0, Columns::new(0, 200).width() - 1);
        assert_eq!(columns.bytes(), 8);
        let text = columns.write(8, &BYTES[..8]);
        assert_eq!(text, "00000008  48 65 6c 6c 6f 2c 20 77  Hello, w");
        let long = Columns::new(0x1_0000_0000, 0).write(0x1_0000_0000, b"");
        assert!(long.starts_with("100000000 "));
    }

    #[test]
    fn a_byte_has_a_place_in_both_columns() {
        for width in [0, 200] {
            let columns = Columns::new(0, width);
            for index in 0..columns.bytes() as usize {
                for side in [Side::Hex, Side::Text] {
                    for place in columns.places(index..index + 1, side) {
                        assert_eq!(columns.hit(place as f32 + 0.5), (side, index));
                    }
                }
            }
            assert_eq!(columns.hit(-9.), (Side::Hex, 0));
            let last = columns.bytes() as usize - 1;
            assert_eq!(columns.hit(900.), (Side::Text, last));
        }
    }

    #[test]
    fn a_part_ends_between_two_characters() {
        let columns = Columns::new(0, 200);
        let text = columns.write(0, b"\0\0ab\0");
        let part = |bytes, side| &text[columns.part(&text, bytes, side)];
        assert_eq!(part(1..3, Side::Hex), "00 61");
        assert_eq!(part(1..3, Side::Text), "·a");
        assert_eq!(part(4..5, Side::Text), "·");
        assert_eq!(part(0..0, Side::Text), "");
    }

    #[test]
    fn some_bytes_have_no_character() {
        let runs: Vec<_> = hidden_bytes(b"\0\0ab c\n").collect();
        assert_eq!(runs, [0..2, 6..7]);
        assert_eq!(write_hex(b"\x00\xff"), "00 ff");
    }
}
