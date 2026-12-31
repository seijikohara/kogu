//! The text of the rows, and the places of the bytes in the text.
//!
//! A row contains the position, 16 bytes as hexadecimal numbers, and the 16 characters.
//! The font has equal widths, so the number of a character gives its place.

use std::{fmt::Write as _, ops::Range};

/// The number of bytes in a row.
pub const ROW: usize = 16;
/// The number of digits for positions below 4 GB.
const LEAST_DIGITS: usize = 8;
/// The number of spaces between the columns.
const GAP: usize = 2;
/// The characters of a byte: two digits and a space.
const HEX_WIDTH: usize = 3;
/// A space separates the two halves of the numbers.
const HALF: usize = ROW / 2;
/// The sign for a byte without a visible ASCII character.
const HIDDEN: char = '.';

/// The column of a byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Hex,
    Text,
}

/// The places of the columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    digits: usize,
}

impl Line {
    /// Creates the places for positions up to `last`.
    pub fn new(last: u64) -> Self {
        let digits = last.checked_ilog(16).unwrap_or_default() as usize + 1;
        Self {
            digits: digits.max(LEAST_DIGITS),
        }
    }

    fn hex_start(self) -> usize {
        self.digits + GAP
    }

    fn text_start(self) -> usize {
        // The last number has no space, and the halves have one.
        self.hex_start() + ROW * HEX_WIDTH + GAP
    }

    /// Returns the number of characters in a complete row.
    pub fn width(self) -> usize {
        self.text_start() + ROW
    }

    /// Returns the characters of the position.
    pub fn position(self) -> Range<usize> {
        0..self.digits
    }

    /// Writes a row.
    pub fn write(self, position: u64, bytes: &[u8]) -> String {
        let mut line = String::with_capacity(self.width());
        // Writing to a string always succeeds.
        let _ = write!(line, "{position:0digits$x}", digits = self.digits);
        for (index, byte) in bytes.iter().enumerate() {
            let start = self.hex(index);
            let _ = write!(line, "{:start$}", "", start = start - line.len());
            let _ = write!(line, "{byte:02x}");
        }
        let start = self.text_start() - line.len();
        let _ = write!(line, "{:start$}", "");
        line.extend(bytes.iter().map(|byte| character(*byte).unwrap_or(HIDDEN)));
        line
    }

    fn hex(self, index: usize) -> usize {
        self.hex_start() + index * HEX_WIDTH + usize::from(index >= HALF)
    }

    /// Returns the characters of some bytes of a row in a column.
    pub fn range(self, bytes: Range<usize>, side: Side) -> Range<usize> {
        if bytes.is_empty() {
            return 0..0;
        }
        match side {
            Side::Hex => self.hex(bytes.start)..self.hex(bytes.end - 1) + 2,
            Side::Text => self.text_start() + bytes.start..self.text_start() + bytes.end,
        }
    }

    /// Returns the column and the byte at a place in the row. The unit is characters.
    pub fn hit(self, place: f32) -> (Side, usize) {
        // The middle of the gap separates the columns.
        let text = self.text_start() as f32;
        if place >= text - GAP as f32 / 2. {
            let index = (place - text).max(0.) as usize;
            return (Side::Text, index.min(ROW - 1));
        }
        // Half a space belongs to each neighbor.
        let is_before = |index: &usize| place >= self.hex(*index) as f32 - 0.5;
        let index = (0..ROW).rev().find(is_before).unwrap_or_default();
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

/// Writes bytes as hexadecimal numbers with 16 bytes in a line.
pub fn write_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * HEX_WIDTH);
    for (index, byte) in bytes.iter().enumerate() {
        if index > 0 {
            text.push(if index % ROW == 0 { '\n' } else { ' ' });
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
    fn a_row_has_three_columns() {
        let line = Line::new(0x20);
        let text = line.write(0x10, BYTES);
        let numbers = "48 65 6c 6c 6f 2c 20 77  6f 72 6c 64 21 0a 00 ff";
        assert_eq!(text, format!("00000010  {numbers}  Hello, world!..."));
        assert_eq!(text.len(), line.width());
        assert_eq!(&text[line.position()], "00000010");
        // The characters of a short row have the same place.
        let short = line.write(0x20, b"Hi");
        assert_eq!(short.find("Hi"), text.find("Hello"));
        assert!(Line::new(u64::MAX).write(u64::MAX, b"").len() > 16);
    }

    #[test]
    fn a_byte_has_a_place_in_both_columns() {
        let line = Line::new(0);
        let text = line.write(0, BYTES);
        assert_eq!(&text[line.range(0..2, Side::Hex)], "48 65");
        assert_eq!(&text[line.range(7..9, Side::Hex)], "77  6f");
        assert_eq!(&text[line.range(7..12, Side::Text)], "world");
        assert!(line.range(3..3, Side::Hex).is_empty());
        for index in 0..ROW {
            for side in [Side::Hex, Side::Text] {
                let place = line.range(index..index + 1, side);
                for part in place {
                    assert_eq!(line.hit(part as f32 + 0.5), (side, index));
                }
            }
        }
        assert_eq!(line.hit(0.), (Side::Hex, 0));
        assert_eq!(line.hit(-9.), (Side::Hex, 0));
        assert_eq!(line.hit(900.), (Side::Text, 15));
    }

    #[test]
    fn some_bytes_have_no_character() {
        let runs: Vec<_> = hidden_bytes(b"\0\0ab c\n").collect();
        assert_eq!(runs, [0..2, 6..7]);
    }

    #[test]
    fn the_copy_has_16_numbers_in_a_line() {
        assert_eq!(write_hex(b"\x00\xff"), "00 ff");
        let text = write_hex(&[1; 18]);
        assert_eq!(text.lines().count(), 2);
        assert_eq!(text.lines().last(), Some("01 01"));
    }
}
