//! Parts of a text with their positions.

use std::ops::Range;

use kogu_tool::Problem;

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
            text: source.trim(),
            start: source.len() - source.trim_start().len(),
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
