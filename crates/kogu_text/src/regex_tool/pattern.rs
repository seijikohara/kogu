//! The pattern in the field.

use std::ops::Range;

/// The options of a pattern.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flags {
    pub ignores_case: bool,
    pub is_multiline: bool,
    pub dot_matches_newline: bool,
    pub ignores_whitespace: bool,
}

/// The parts of a pattern with slashes, such as `/a+/gi`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slashed<'a> {
    /// The place of the pattern in the text.
    pub place: Range<usize>,
    /// The letters after the last slash.
    pub letters: &'a str,
}

/// The letters that JavaScript, PCRE, Perl, and Ruby use.
const LETTERS: &str = "dgimsuvxy";

/// Reads a pattern with slashes, as in JavaScript. A slash in the pattern needs a `\` or
/// a set, so a path such as `/usr/lib/` is no pattern.
pub fn read_slashed(text: &str) -> Option<Slashed<'_>> {
    let inner = text.strip_prefix('/')?;
    let (body, letters) = inner.rsplit_once('/')?;
    let is_known = letters.chars().all(|letter| LETTERS.contains(letter));
    if body.is_empty() || !is_known {
        return None;
    }
    let (mut is_escaped, mut is_in_set) = (false, false);
    for character in body.chars() {
        match character {
            _ if is_escaped => is_escaped = false,
            '\\' => is_escaped = true,
            '[' => is_in_set = true,
            ']' => is_in_set = false,
            '/' if !is_in_set => return None,
            _ => {}
        }
    }
    (!is_escaped && !is_in_set).then_some(Slashed {
        place: 1..body.len() + 1,
        letters,
    })
}

impl Flags {
    /// Adds the flags of the letters. Other letters have no effect on the tool, because it
    /// always finds all matches and reads Unicode.
    pub fn add(&mut self, letters: &str) {
        for letter in letters.chars() {
            match letter {
                'i' => self.ignores_case = true,
                'm' => self.is_multiline = true,
                's' => self.dot_matches_newline = true,
                'x' => self.ignores_whitespace = true,
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pattern_with_slashes_has_flags() {
        let read = |text| {
            let slashed = read_slashed(text)?;
            Some((&text[slashed.place], slashed.letters))
        };
        assert_eq!(read("/a+/gi"), Some(("a+", "gi")));
        assert_eq!(read("/a\\/b[/]/"), Some(("a\\/b[/]", "")));
        for text in ["a+", "/", "//", "/a", "/usr/lib/", "/a/b", "/a\\/", "/[a/"] {
            assert_eq!(read(text), None, "{text}");
        }
        let mut flags = Flags::default();
        flags.add("gimsx");
        assert!(flags.ignores_case && flags.is_multiline);
        assert!(flags.dot_matches_newline && flags.ignores_whitespace);
    }
}
