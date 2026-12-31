//! The text of a result, and its form.

use kogu_tool::Choice;

/// The highest number of bytes in a result. The window stays fast with a longer text only
/// for a moment.
pub const MAX_TEXT: usize = 20_000_000;

/// How a text shows its levels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// Spaces for each level.
    Spaces(usize),
    /// A tab for each level.
    Tab,
    /// All in as few bytes as possible.
    Compact,
}

/// The styles in the window.
pub const STYLES: &[Choice] = &[
    Choice::new("two", "2 spaces"),
    Choice::new("four", "4 spaces"),
    Choice::new("tab", "Tab"),
    Choice::new("compact", "Compact"),
];

impl Style {
    /// The usual style.
    pub const TWO: Self = Self::Spaces(2);

    /// Returns the style of a choice in [`STYLES`].
    pub fn from_choice(id: &str) -> Self {
        match id {
            "four" => Self::Spaces(4),
            "tab" => Self::Tab,
            "compact" => Self::Compact,
            _ => Self::TWO,
        }
    }

    /// Returns the space before a line.
    pub fn indent(self, level: usize) -> String {
        match self {
            Self::Spaces(width) => " ".repeat(width * level),
            Self::Tab => "\t".repeat(level),
            Self::Compact => String::new(),
        }
    }
}

/// A growing text with at most [`MAX_TEXT`] bytes.
#[derive(Debug)]
pub struct Output {
    /// The text.
    pub text: String,
    /// Whether the text ended at the limit. A writer stops as soon as it sees the value.
    pub is_full: bool,
    limit: usize,
}

impl Default for Output {
    fn default() -> Self {
        Self::with_limit(MAX_TEXT)
    }
}

impl Output {
    /// Creates an empty text with another limit in bytes.
    pub const fn with_limit(limit: usize) -> Self {
        Self {
            text: String::new(),
            is_full: false,
            limit,
        }
    }

    /// Adds a text up to the limit. The function ignores all texts after the limit.
    pub fn push(&mut self, text: &str) {
        if self.is_full {
            return;
        }
        let space = self.limit.saturating_sub(self.text.len());
        self.is_full = text.len() > space;
        self.text.push_str(&text[..text.floor_char_boundary(space)]);
    }

    /// Starts a new line at a level. The compact style has no lines.
    pub fn line(&mut self, style: Style, level: usize) {
        if style != Style::Compact {
            self.push("\n");
            self.push(&style.indent(level));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_output_stops_at_the_limit() {
        let mut output = Output::default();
        let part = "a".repeat(MAX_TEXT / 2);
        output.push(&part);
        output.push(&part);
        assert!(!output.is_full);
        output.push("b");
        output.push("");
        assert!(output.is_full);
        assert_eq!(output.text.len(), MAX_TEXT);
        let mut output = Output::with_limit(4);
        output.push("a名前");
        assert_eq!(output.text, "a名");
        assert!(output.is_full);
    }

    #[test]
    fn each_choice_has_a_style() {
        let styles: Vec<_> = STYLES
            .iter()
            .map(|choice| Style::from_choice(choice.id).indent(2))
            .collect();
        assert_eq!(styles, ["    ", "        ", "\t\t", ""]);
    }
}
