//! Finds the blocks of a PEM text.

use std::{fmt, ops::Range};

use crate::bytes;

const BEGIN: &str = "-----BEGIN ";
const END: &str = "-----END ";
const DASHES: &str = "-----";

/// A block between a `BEGIN` line and an `END` line.
pub struct Block<'a> {
    /// The type of the content, such as `CERTIFICATE`.
    pub label: &'a str,
    /// The decoded content. `None` means that the block is not complete or not Base64.
    pub content: Option<Vec<u8>>,
    /// Whether the block has headers, such as `Proc-Type: 4,ENCRYPTED`.
    pub has_headers: bool,
    /// The bytes of the block in the text.
    pub place: Range<usize>,
}

/// The content can be a private key, so the output contains only its length.
impl fmt::Debug for Block<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Block")
            .field("label", &self.label)
            .field("bytes", &self.content.as_ref().map(Vec::len))
            .field("place", &self.place)
            .finish_non_exhaustive()
    }
}

/// Returns the start of a `BEGIN` line, or `None` if the text has no block.
pub fn start(text: &str) -> Option<usize> {
    text.find(BEGIN)
}

/// Returns all blocks. Other text between the blocks has no effect, so the output of
/// `openssl s_client` also works.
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
        let body_start = label_start + label.len() + DASHES.len();
        let body = &text[body_start..];
        // A new block can start before the end of a damaged one.
        let next = body.find(BEGIN).unwrap_or(body.len());
        let Some(length) = body[..next].find(END) else {
            blocks.push(Block {
                label,
                content: None,
                has_headers: false,
                place: begin..body_start,
            });
            position = body_start;
            continue;
        };
        let end = body_start + length + END.len();
        let line = &body[length + END.len()..next];
        let line = line.lines().next().unwrap_or_default();
        let (content, has_headers) = content(&body[..length]);
        blocks.push(Block {
            label,
            content,
            has_headers,
            place: begin..end + line.trim_end().len(),
        });
        position = end;
    }
    blocks
}

/// Writes a block as `openssl` does.
pub fn write(label: &str, content: &[u8]) -> String {
    /// The length of a line. RFC 7468 defines the number.
    const LINE_LENGTH: usize = 64;
    let mut text = format!("{BEGIN}{label}{DASHES}\n");
    for (index, digit) in data_encoding::BASE64.encode(content).chars().enumerate() {
        if index > 0 && index % LINE_LENGTH == 0 {
            text.push('\n');
        }
        text.push(digit);
    }
    text.push_str(&format!("\n{END}{label}{DASHES}\n"));
    text
}

/// Decodes the lines of a block. RFC 1421 separates the headers with an empty line.
fn content(body: &str) -> (Option<Vec<u8>>, bool) {
    let body = body.trim_start_matches([' ', '\t', '\r', '\n']);
    let has_headers = body.lines().next().is_some_and(|line| line.contains(':'));
    let base64 = if has_headers {
        let mut lines = body.split_inclusive('\n');
        let header: usize = lines
            .by_ref()
            .take_while(|line| !line.trim().is_empty())
            .map(str::len)
            .sum();
        &body[header..]
    } else {
        body
    };
    let content = bytes::from_base64(base64).filter(|content| !content.is_empty());
    (content, has_headers)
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
        assert_eq!(blocks[0].content, Some(vec![0, 1, 2]));
        assert_eq!(
            &text[blocks[0].place.clone()],
            "-----BEGIN A-----\r\nAAEC\r\n-----END A-----"
        );
        assert_eq!(blocks[1].label, "B C");
        assert_eq!(blocks[1].content, Some(vec![3]));
        assert_eq!(blocks[1].place.end, text.len());
    }

    #[test]
    fn a_block_can_have_headers() {
        let text =
            "-----BEGIN K-----\nProc-Type: 4,ENCRYPTED\nDEK-Info: a\n\nAAEC\n-----END K-----";
        let blocks = blocks(text);
        assert!(blocks[0].has_headers);
        assert_eq!(blocks[0].content, Some(vec![0, 1, 2]));
    }

    #[test]
    fn a_damaged_block_has_no_content() {
        for text in [
            "-----BEGIN A-----",
            "-----BEGIN A-----\n値\n-----END A-----",
            "-----BEGIN A-----\n-----END A-----",
        ] {
            let blocks = blocks(text);
            assert_eq!(blocks.len(), 1, "{text}");
            assert_eq!(blocks[0].content, None, "{text}");
        }
        let text = "-----BEGIN A-----\nAAEC\n-----BEGIN B-----\nAAEC\n-----END B-----";
        let blocks = blocks(text);
        assert_eq!(blocks[0].content, None);
        assert_eq!(blocks[1].content, Some(vec![0, 1, 2]));
        assert!(super::blocks("-----BEGIN ").is_empty());
        assert!(super::blocks("-----BEGIN A\n-----").is_empty());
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
