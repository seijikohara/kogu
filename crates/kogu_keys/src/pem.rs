//! Finds the blocks of a PEM text.

use std::{fmt, ops::Range};

const BEGIN: &str = "-----BEGIN ";
const END: &str = "-----END ";
const DASHES: &str = "-----";

/// A block between a `BEGIN` line and an `END` line.
#[derive(PartialEq, Eq)]
pub struct Block<'a> {
    /// The type of the content, such as `PUBLIC KEY`.
    pub label: &'a str,
    /// The lines between the `BEGIN` line and the `END` line. `None` means that the block
    /// has no end.
    pub body: Option<&'a str>,
    /// The bytes of the block in the text.
    pub place: Range<usize>,
}

/// The content can be a private key, so the output contains only its length.
impl fmt::Debug for Block<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Block")
            .field("label", &self.label)
            .field("bytes", &self.body.map(str::len))
            .field("place", &self.place)
            .finish()
    }
}

/// Returns all blocks. Other text between the blocks has no effect.
pub fn blocks(text: &str) -> Vec<Block<'_>> {
    let mut blocks = Vec::new();
    let mut position = 0;
    while let Some(found) = text[position..].find(BEGIN) {
        let begin = position + found;
        let label_start = begin + BEGIN.len();
        let line = &text[label_start..];
        let label = line.find(DASHES).map(|length| &line[..length]);
        let Some(label) = label.filter(|label| !label.contains('\n')) else {
            position = label_start;
            continue;
        };
        let start = label_start + label.len() + DASHES.len();
        // A new block can start before the end of a damaged one.
        let rest = &text[start..];
        let rest = &rest[..rest.find(BEGIN).unwrap_or(rest.len())];
        let (body, end) = match rest.find(END) {
            Some(length) => {
                let line = rest[length..].lines().next().unwrap_or_default();
                let end = start + length + line.trim_end().len();
                (Some(&rest[..length]), end)
            }
            None => (None, start),
        };
        blocks.push(Block {
            label,
            body,
            place: begin..end,
        });
        position = end;
    }
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_blocks_have_their_place() {
        let text = "a\n-----BEGIN A-----\r\nAAEC\r\n-----END A-----\r\nb\n-----BEGIN B C-----\nAw==\n-----END B C-----";
        let blocks = blocks(text);
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].label, "A");
        assert_eq!(blocks[0].body, Some("\r\nAAEC\r\n"));
        assert_eq!(
            &text[blocks[0].place.clone()],
            "-----BEGIN A-----\r\nAAEC\r\n-----END A-----"
        );
        assert_eq!(blocks[1].label, "B C");
        assert_eq!(blocks[1].place.end, text.len());
    }

    #[test]
    fn a_damaged_block_has_no_body() {
        let text = "-----BEGIN A-----\nAAEC\n-----BEGIN B-----\nAAEC\n-----END B-----";
        let blocks = blocks(text);
        assert_eq!(blocks[0].body, None);
        assert_eq!(blocks[1].body, Some("\nAAEC\n"));
        assert_eq!(super::blocks("-----BEGIN A-----").len(), 1);
        for text in ["", "-----BEGIN ", "-----BEGIN A\n-----", "-----BEGIN 値"] {
            assert!(super::blocks(text).is_empty(), "{text}");
        }
    }

    /// Each step must examine only the text until the next block. Otherwise, a line with many
    /// blocks needs a time that grows with the square of its length.
    #[test]
    fn a_long_line_with_many_blocks_is_fast() {
        for unit in ["-----BEGIN ", "-----BEGIN A----------END A----- "] {
            let text = unit.repeat(4_000_000 / unit.len());
            let start = std::time::Instant::now();
            assert!(!blocks(&text).is_empty());
            assert!(start.elapsed().as_secs() < 5, "{unit}");
        }
    }
}
