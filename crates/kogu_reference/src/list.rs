//! Texts with one value per line.

use kogu_tool::Problem;

use crate::network::move_place;

/// The number of values between two checks for a cancellation.
pub const CHECK_INTERVAL: usize = 1024;

/// A value in a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item<'a> {
    /// The number of the line. It starts at 1.
    pub line: usize,
    /// The value without spaces, without a comma at the end, and without a comment.
    pub text: &'a str,
    /// The position of the value in the list.
    start: usize,
}

impl Item<'_> {
    /// Moves the place of a problem from the value to the list, and names the field.
    pub fn problem(&self, problem: Problem, field: &'static str) -> Problem {
        move_place(problem, self.start).in_field(field)
    }
}

/// Returns the values of a list. A `#` starts a comment.
pub fn items(text: &str) -> impl Iterator<Item = Item<'_>> {
    let mut start = 0;
    text.split('\n')
        .enumerate()
        .filter_map(move |(index, line)| {
            let line_start = start;
            start += line.len() + 1;
            let content = line.split('#').next().unwrap_or_default();
            let is_space = |c: char| c.is_whitespace() || c == '\u{feff}';
            let value = content.trim_start_matches(is_space);
            let offset = content.len() - value.len();
            let value = value.trim_end_matches(|c| is_space(c) || matches!(c, ',' | ';'));
            (!value.is_empty()).then_some(Item {
                line: index + 1,
                text: value,
                start: line_start + offset,
            })
        })
}

/// Creates the problem for a list that has only comments and empty lines.
pub fn empty(noun: &str, field: &'static str) -> Problem {
    Problem::new(format!("The list contains no {noun}."))
        .hint(format!("Type one {noun} per line."))
        .in_field(field)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_has_values_with_places() {
        let text = "\u{feff}a\r\n\n  # 値\n b c, # x\r\n;\nd";
        let found: Vec<_> = items(text).map(|item| (item.line, item.text)).collect();
        assert_eq!(found, [(1, "a"), (4, "b c"), (6, "d")]);
        for item in items(text) {
            assert_eq!(&text[item.start..item.start + item.text.len()], item.text);
        }
        let last = items(text).last().unwrap();
        let problem = last.problem(Problem::new("Wrong.").at(0..1), "source");
        assert_eq!(problem.place, Some(text.len() - 1..text.len()));
        assert_eq!(items("").count(), 0);
    }
}
