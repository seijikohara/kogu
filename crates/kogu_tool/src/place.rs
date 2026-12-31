//! Positions in a text.

use std::ops::Range;

/// Returns the line and the column of a byte. Both start at 1, and a column counts
/// characters. A position inside a character belongs to the character.
pub fn line_and_column(text: &str, offset: usize) -> (usize, usize) {
    let offset = floor(text, offset);
    let before = &text[..offset];
    let start = before.rfind('\n').map_or(0, |index| index + 1);
    let line = before.matches('\n').count() + 1;
    (line, text[start..offset].chars().count() + 1)
}

/// Returns the byte at a line and a column. Both start at 1, and a column counts
/// characters. A position after the end of a line is the end of the line, and a line
/// after the end of the text is the end of the text.
pub fn offset(text: &str, line: usize, column: usize) -> usize {
    let mut start = 0;
    for _ in 1..line {
        match text[start..].find('\n') {
            Some(index) => start += index + 1,
            None => return text.len(),
        }
    }
    let content = text[start..].split('\n').next().unwrap_or_default();
    let content = content.strip_suffix('\r').unwrap_or(content);
    let column = content.char_indices().nth(column.saturating_sub(1));
    start + column.map_or(content.len(), |(index, _)| index)
}

/// Returns the bytes of the character at a position. The range is empty at the end of
/// the text.
pub fn character(text: &str, offset: usize) -> Range<usize> {
    let start = floor(text, offset);
    let length = text[start..].chars().next().map_or(0, char::len_utf8);
    start..start + length
}

/// Moves a position to the start of its character.
fn floor(text: &str, offset: usize) -> usize {
    let mut offset = offset.min(text.len());
    while !text.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_position_has_a_line_and_a_column() {
        let text = "a: 1\n値: 2\r\n";
        assert_eq!(line_and_column(text, 0), (1, 1));
        assert_eq!(line_and_column(text, 4), (1, 5));
        assert_eq!(line_and_column(text, 5), (2, 1));
        assert_eq!(line_and_column(text, 6), (2, 1));
        assert_eq!(line_and_column(text, 8), (2, 2));
        assert_eq!(line_and_column(text, 100), (3, 1));
        assert_eq!(line_and_column("", 0), (1, 1));
    }

    #[test]
    fn a_line_and_a_column_have_a_position() {
        let text = "a: 1\n値: 2\r\nb";
        assert_eq!(offset(text, 1, 1), 0);
        assert_eq!(offset(text, 2, 2), 8);
        assert_eq!(offset(text, 2, 50), 11);
        assert_eq!(offset(text, 3, 1), 13);
        assert_eq!(offset(text, 9, 1), text.len());
        assert_eq!(offset(text, 0, 0), 0);
        for (index, _) in text
            .char_indices()
            .filter(|(_, c)| *c != '\r' && *c != '\n')
        {
            let (line, column) = line_and_column(text, index);
            assert_eq!(offset(text, line, column), index);
        }
    }

    #[test]
    fn a_character_is_complete() {
        assert_eq!(character("a値", 2), 1..4);
        assert_eq!(character("a値", 0), 0..1);
        assert_eq!(character("a値", 4), 4..4);
    }
}
