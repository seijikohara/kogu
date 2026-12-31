//! The longest line in which the search of an editor stays fast.

use gpui_kit::component::{Rope, RopeExt as _};

/// The number of characters in the longest line with a search of the editor.
///
/// The editor draws each match of a visible line, also outside the window. For each match, it
/// counts the continued rows from the start of the line. A line with 50,000 characters and a
/// match in each fourth character needs 95 ms for a drawing without optimization. A line with
/// 100,000 characters needs 235 ms.
pub const SEARCH_LINE_LIMIT: usize = 50_000;

/// Returns whether a text has a line that is too long for the search of the editor.
///
/// The function reads only some lines, so it can follow each key: a longer line contains at
/// least one multiple of the limit.
pub fn has_long_line(text: &Rope) -> bool {
    let steps = 1..=text.len() / SEARCH_LINE_LIMIT;
    steps.into_iter().any(|step| {
        let row = text.offset_to_point(step * SEARCH_LINE_LIMIT).row;
        let line = text.slice_line(row);
        // A character has at least one byte.
        line.len() > SEARCH_LINE_LIMIT && line.len_chars() > SEARCH_LINE_LIMIT
    })
}

/// Returns the same as [`has_long_line`] for a text that is in no editor. The function reads
/// the complete text.
pub fn is_long(text: &str) -> bool {
    let is_long = |line: &str| {
        line.len() > SEARCH_LINE_LIMIT && line.chars().nth(SEARCH_LINE_LIMIT).is_some()
    };
    text.len() > SEARCH_LINE_LIMIT && text.split('\n').any(is_long)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_with_more_characters_than_the_limit_is_long() {
        let line = |length| "a".repeat(length);
        let limit = SEARCH_LINE_LIMIT;
        let short = "short\n".repeat(20_000);
        for (text, expected) in [
            (String::new(), false),
            (line(limit), false),
            (line(limit) + "\n", false),
            (line(limit + 1), true),
            (line(limit + 1) + "\n", true),
            // The position of the line has no effect.
            (format!("{short}{}\n{short}", line(limit)), false),
            (format!("{short}{}\n{short}", line(limit + 1)), true),
            (format!("{}\n{}", line(limit), line(limit)), false),
            (format!("a\n{}", line(limit + 1)), true),
            (format!("{}\r\n", line(limit - 1)), false),
            // Three bytes for each character.
            ("\u{3042}".repeat(limit), false),
            ("\u{3042}".repeat(limit + 1), true),
            (short, false),
        ] {
            assert_eq!(has_long_line(&Rope::from(text.as_str())), expected);
            assert_eq!(is_long(&text), expected);
        }
    }
}
