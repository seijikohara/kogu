//! Parts of a text with their positions.

use std::ops::Range;

use kogu_tool::Problem;

/// Returns a text without the spaces at both ends. Some files start with a byte order mark,
/// and the mark is no part of a value.
pub(crate) fn trim(text: &str) -> &str {
    text.trim_matches(is_space)
}

fn is_space(character: char) -> bool {
    character.is_whitespace() || character == '\u{feff}'
}

/// A part of a text, and its position in the source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Word<'a> {
    /// The text of the part.
    pub(crate) text: &'a str,
    /// The position of the first byte in the source.
    pub(crate) start: usize,
}

impl<'a> Word<'a> {
    /// Returns a text without the spaces at both ends.
    pub(crate) fn trimmed(source: &'a str) -> Self {
        Self {
            text: trim(source),
            start: source.len() - source.trim_start_matches(is_space).len(),
        }
    }

    /// Returns the bytes of the part in the source.
    pub(crate) fn range(self) -> Range<usize> {
        self.start..self.start + self.text.len()
    }

    /// Divides the text at a separator.
    pub(crate) fn split(self, separator: char) -> impl Iterator<Item = Word<'a>> {
        let mut start = self.start;
        self.text.split(separator).map(move |text| {
            let word = Word { text, start };
            start += text.len() + separator.len_utf8();
            word
        })
    }

    /// Creates a problem at the position of the part.
    pub(crate) fn problem(self, message: impl Into<String>) -> Problem {
        Problem::new(message).at(self.range())
    }
}
