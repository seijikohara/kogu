//! Finds bytes in a document.

use std::ops::Range;

use kogu_tool::{Control, Problem, Progress, format};
use memchr::memmem::{Finder, FinderRev};

use super::Content;

/// The number of bytes that the search reads at once.
pub(super) const BLOCK: usize = 1 << 20;
/// The longest text or list of bytes that a search accepts.
const NEEDLE_LIMIT: usize = 65_536;

/// The bytes that a search looks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Needle {
    bytes: Vec<u8>,
    ignores_case: bool,
}

impl Needle {
    /// Creates a needle from bytes.
    ///
    /// # Errors
    ///
    /// Returns a problem if there is no byte, or if there are more than 65,536 bytes.
    pub fn bytes(bytes: Vec<u8>) -> Result<Self, Problem> {
        if bytes.is_empty() {
            return Err(Problem::new("The search has no bytes.").hint("Type a text or bytes."));
        }
        if bytes.len() > NEEDLE_LIMIT {
            let limit = format::count(NEEDLE_LIMIT, "byte");
            return Err(Problem::new(format!("The search has more than {limit}.")));
        }
        Ok(Self {
            bytes,
            ignores_case: false,
        })
    }

    /// Creates a needle from the UTF-8 bytes of a text. The option `ignores_case` applies
    /// to the letters A to Z.
    ///
    /// # Errors
    ///
    /// Returns a problem if the text is empty or too long.
    pub fn text(text: &str, ignores_case: bool) -> Result<Self, Problem> {
        let mut needle = Self::bytes(text.as_bytes().to_vec())?;
        if ignores_case {
            needle.bytes.make_ascii_lowercase();
        }
        needle.ignores_case = ignores_case;
        Ok(needle)
    }

    /// Creates a needle from a hexadecimal text, such as `DE AD` or `0xDE, 0xAD`.
    ///
    /// # Errors
    ///
    /// Returns a problem if the text is empty, is too long, or has another character.
    pub fn hexadecimal(text: &str) -> Result<Self, Problem> {
        Self::bytes(parse_hexadecimal(text)?)
    }
}

/// Reads a hexadecimal text. Spaces, commas, colons, and `0x` can be between two bytes.
///
/// # Errors
///
/// Returns a problem with the position of a wrong character or of a single digit.
pub fn parse_hexadecimal(text: &str) -> Result<Vec<u8>, Problem> {
    let mut bytes = Vec::with_capacity(text.len() / 2);
    let mut high: Option<(usize, u32)> = None;
    let mut characters = text.char_indices().peekable();
    while let Some((index, character)) = characters.next() {
        if character == '0' && high.is_none() {
            let is_prefix = |(_, next): &(usize, char)| matches!(next, 'x' | 'X');
            if characters.next_if(is_prefix).is_some() {
                continue;
            }
        }
        let is_separator = character.is_whitespace() || matches!(character, ',' | ':' | '-');
        match (character.to_digit(16), high.take()) {
            (Some(digit), None) => high = Some((index, digit)),
            (Some(digit), Some((_, high))) => {
                bytes.push(u8::try_from(high * 16 + digit).unwrap_or(u8::MAX));
            }
            (None, None) if is_separator => {}
            (None, Some((index, _))) if is_separator => return Err(single_digit(index)),
            (None, _) => {
                return Err(
                    Problem::new(format!("{character:?} is not a hexadecimal digit."))
                        .hint("Use the digits 0 to 9 and A to F.")
                        .at(index..index + character.len_utf8()),
                );
            }
        }
    }
    match high {
        Some((index, _)) => Err(single_digit(index)),
        None => Ok(bytes),
    }
}

fn single_digit(index: usize) -> Problem {
    Problem::new("A byte has only one hexadecimal digit.")
        .hint("Type two digits for each byte.")
        .at(index..index + 1)
}

/// The direction of a search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// To the end of the document.
    Forward,
    /// To the start of the document.
    Backward,
}

/// The place of the bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// The bytes in the document.
    pub range: Range<u64>,
    /// Whether the search continued at the other end of the document.
    pub has_wrapped: bool,
}

impl Content {
    /// Finds the next bytes. A forward search returns the first place that starts at
    /// `from` or later. A backward search returns the last place that starts before
    /// `from`. The search then continues at the other end.
    ///
    /// # Errors
    ///
    /// Returns a problem if the file is not readable any more, or if the user cancels
    /// the search.
    pub fn find(
        &self,
        needle: &Needle,
        from: u64,
        direction: Direction,
        control: &Control,
    ) -> Result<Option<Found>, Problem> {
        let length = needle.bytes.len() as u64;
        let Some(starts) = self.len().checked_sub(length).map(|last| last + 1) else {
            return Ok(None);
        };
        let from = from.min(starts);
        let parts = match direction {
            Direction::Forward => [from..starts, 0..from],
            Direction::Backward => [0..from, from..starts],
        };
        let mut done = 0;
        for (part, has_wrapped) in parts.into_iter().zip([false, true]) {
            let start = self.find_in(needle, part, direction, &mut done, control)?;
            if let Some(start) = start {
                let range = start..start + length;
                return Ok(Some(Found { range, has_wrapped }));
            }
        }
        Ok(None)
    }

    /// Finds the first or the last place that starts in `starts`.
    fn find_in(
        &self,
        needle: &Needle,
        starts: Range<u64>,
        direction: Direction,
        done: &mut u64,
        control: &Control,
    ) -> Result<Option<u64>, Problem> {
        let first = Finder::new(&needle.bytes);
        let last = FinderRev::new(&needle.bytes);
        let mut rest = starts;
        while !rest.is_empty() {
            control.check()?;
            let size = (rest.end - rest.start).min(BLOCK as u64);
            let block = match direction {
                Direction::Forward => rest.start..rest.start + size,
                Direction::Backward => rest.end - size..rest.end,
            };
            // A place at the end of the block needs the bytes after the block.
            let end = block.end + needle.bytes.len() as u64 - 1;
            let mut bytes = self.read(block.start..end)?;
            if needle.ignores_case {
                bytes.make_ascii_lowercase();
            }
            let place = match direction {
                Direction::Forward => first.find(&bytes),
                Direction::Backward => last.rfind(&bytes),
            };
            if let Some(place) = place {
                return Ok(Some(block.start + place as u64));
            }
            match direction {
                Direction::Forward => rest.start = block.end,
                Direction::Backward => rest.end = block.start,
            }
            *done += size;
            control.report(Progress {
                done: *done,
                total: Some(self.len()),
                text: format!("{} searched", format::bytes(*done)),
            });
        }
        Ok(None)
    }
}
