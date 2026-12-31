//! The tools for texts and lists.

mod characters;
mod compare;
mod letter_case;
mod lists;
mod markdown;
mod outcome;
mod placeholder;
mod regex_tool;

use kogu_tool::Tool;

/// Returns the tools of the crate in the order of the sidebar.
pub fn tools() -> Vec<Box<dyn Tool>> {
    vec![
        Box::new(compare::Compare),
        Box::new(regex_tool::Regex),
        Box::new(letter_case::LetterCase),
        Box::new(lists::Lists),
        Box::new(characters::Characters),
        Box::new(markdown::Markdown),
        Box::new(placeholder::PlaceholderText),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_tools_follow_the_rules() {
        kogu_tool::testing::check(&tools());
    }
}
