//! The characters of a line on the screen, and their columns.
//!
//! The font for code has equal widths. A character from East Asia needs two columns.

use std::{borrow::Cow, ops::Range};

use unicode_width::UnicodeWidthChar as _;

/// The distance between two tab stops.
const TAB_WIDTH: usize = 4;
/// The first sign for a control character in Unicode. The signs have the order of ASCII.
const CONTROL_SIGNS: u32 = 0x2400;
/// The sign for the control character DEL.
const DELETE_SIGN: char = '\u{2421}';
/// The sign for control characters outside ASCII.
const OTHER_SIGN: char = '\u{fffd}';

/// A line as the window shows it: a tab is spaces, and a control character is a sign.
#[derive(Clone)]
pub struct Line<'a> {
    pub text: Cow<'a, str>,
    /// The start in `text` for each byte of the original line and for its end. The vector
    /// is empty if both are equal.
    starts: Vec<u32>,
}

impl<'a> Line<'a> {
    pub fn new(original: &'a str) -> Self {
        if !original.contains(char::is_control) {
            return Self {
                text: Cow::Borrowed(original),
                starts: Vec::new(),
            };
        }
        let mut text = String::with_capacity(original.len() + TAB_WIDTH);
        let mut starts = Vec::with_capacity(original.len() + 1);
        let mut column = 0;
        for character in original.chars() {
            let start = text.len() as u32;
            starts.extend(std::iter::repeat_n(start, character.len_utf8()));
            if character == '\t' {
                let width = TAB_WIDTH - column % TAB_WIDTH;
                text.extend(std::iter::repeat_n(' ', width));
                column += width;
            } else {
                let character = sign(character);
                text.push(character);
                column += width(character);
            }
        }
        starts.push(text.len() as u32);
        Self {
            text: Cow::Owned(text),
            starts,
        }
    }

    /// Copies the text of the original line.
    pub fn into_owned(self) -> Line<'static> {
        Line {
            text: Cow::Owned(self.text.into_owned()),
            starts: self.starts,
        }
    }

    /// Returns the place in the shown text for a range of the original line.
    pub fn range(&self, original: &Range<usize>) -> Range<usize> {
        let place = |offset: usize| {
            let place = self.starts.get(offset).map(|place| *place as usize);
            let place = place.unwrap_or(offset).min(self.text.len());
            self.text.floor_char_boundary(place)
        };
        place(original.start)..place(original.end).max(place(original.start))
    }

    /// Divides the line into parts that are at most `columns` wide. An empty line has one
    /// part.
    pub fn parts(&self, columns: usize) -> Vec<Range<usize>> {
        let columns = columns.max(2);
        let text = &*self.text;
        let mut parts = Vec::new();
        let (mut start, mut column) = (0, 0);
        if text.is_ascii() {
            while text.len() - start > columns {
                parts.push(start..start + columns);
                start += columns;
            }
        } else {
            for (index, character) in text.char_indices() {
                let width = width(character);
                if column + width > columns {
                    parts.push(start..index);
                    (start, column) = (index, 0);
                }
                column += width;
            }
        }
        parts.push(start..text.len());
        parts
    }

    /// Returns the characters in some columns, and the first column of the result.
    pub fn visible(&self, columns: Range<usize>) -> (Range<usize>, usize) {
        let text = &*self.text;
        if text.is_ascii() {
            let start = columns.start.min(text.len());
            return (start..columns.end.clamp(start, text.len()), start);
        }
        let mut first = None;
        let mut column = 0;
        for (index, character) in text.char_indices() {
            if column >= columns.end {
                let (start, column) = first.unwrap_or((index, column));
                return (start..index, column);
            }
            if first.is_none() && column >= columns.start {
                first = Some((index, column));
            }
            column += width(character);
        }
        let (start, column) = first.unwrap_or((text.len(), column));
        (start..text.len(), column)
    }
}

fn sign(character: char) -> char {
    match character {
        '\u{7f}' => DELETE_SIGN,
        '\0'..='\u{1f}' => {
            char::from_u32(CONTROL_SIGNS + u32::from(character)).unwrap_or(OTHER_SIGN)
        }
        character if character.is_control() => OTHER_SIGN,
        character => character,
    }
}

fn width(character: char) -> usize {
    character.width().unwrap_or_default()
}

/// Returns the number of columns of an original line.
pub fn columns(original: &str) -> usize {
    let is_plain = |byte: &u8| matches!(byte, b' '..=b'~');
    if original.as_bytes().iter().all(is_plain) {
        return original.len();
    }
    Line::new(original).text.chars().map(width).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tab_and_a_control_character_are_visible() {
        let line = Line::new("a\tb\0\u{7f}\r");
        assert_eq!(line.text, "a   b␀␡␍");
        assert_eq!(&line.text[line.range(&(1..3))], "   b");
        assert_eq!(&line.text[line.range(&(3..4))], "␀");
        assert_eq!(line.range(&(6..6)), line.text.len()..line.text.len());
        assert_eq!(columns("a\tb"), 5);
        // A range outside the line does not stop the app.
        assert_eq!(Line::new("ab").range(&(1..9)), 1..2);
    }

    #[test]
    fn a_long_line_has_several_parts() {
        let texts = |text: &str, columns| -> Vec<String> {
            let line = Line::new(text);
            let parts = line.parts(columns).into_iter();
            parts.map(|part| line.text[part].to_owned()).collect()
        };
        assert_eq!(texts("abcdefg", 3), ["abc", "def", "g"]);
        assert_eq!(texts("abcdef", 3), ["abc", "def"]);
        assert_eq!(texts("", 3), [""]);
        // A wide character does not continue in the next row.
        assert_eq!(texts("a灯籠b", 4), ["a灯", "籠b"]);
        assert_eq!(texts("灯籠", 0), ["灯", "籠"]);
        assert_eq!(columns("a灯籠b"), 6);
    }

    #[test]
    fn the_visible_columns_select_characters() {
        let line = Line::new("abcdef");
        assert_eq!(line.visible(2..4), (2..4, 2));
        assert_eq!(line.visible(9..12), (6..6, 6));
        let line = Line::new("a灯籠b");
        // The first column is the second half of a character.
        let (range, column) = line.visible(2..5);
        assert_eq!((&line.text[range], column), ("籠", 3));
        let (range, column) = line.visible(0..99);
        assert_eq!((&line.text[range], column), ("a灯籠b", 0));
    }
}
