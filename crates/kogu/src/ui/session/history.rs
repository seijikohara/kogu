//! The texts that the user sent earlier.

use std::collections::VecDeque;

/// The highest number of the texts. They stay only in the memory.
const LIMIT: usize = 50;

/// The sent texts, and the place of the user in them.
#[derive(Default)]
pub struct History {
    /// The oldest text is first.
    texts: VecDeque<String>,
    /// The recalled text. `None` means that the user edits a new text.
    position: Option<usize>,
    /// The new text before the first recall.
    draft: String,
}

impl History {
    /// Adds a sent text at the end.
    pub fn add(&mut self, text: String) {
        self.position = None;
        self.draft.clear();
        if self.texts.back() != Some(&text) {
            self.texts.push_back(text);
        }
        if self.texts.len() > LIMIT {
            self.texts.pop_front();
        }
    }

    /// Returns the text before the present one, and keeps `present` for the way back.
    pub fn earlier(&mut self, present: &str) -> Option<String> {
        let position = self.position.unwrap_or(self.texts.len()).checked_sub(1)?;
        if self.position.is_none() {
            present.clone_into(&mut self.draft);
        }
        self.position = Some(position);
        self.texts.get(position).cloned()
    }

    /// Returns the text after the present one. The last one is the new text.
    pub fn later(&mut self) -> Option<String> {
        let position = self.position? + 1;
        let text = self.texts.get(position);
        self.position = text.is_some().then_some(position);
        Some(text.unwrap_or(&self.draft).clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_user_goes_back_and_returns_to_the_new_text() {
        let mut history = History::default();
        assert_eq!(history.earlier("new"), None);
        assert_eq!(history.later(), None);
        for text in ["one", "two", "two"] {
            history.add(text.to_owned());
        }
        assert_eq!(history.earlier("new").as_deref(), Some("two"));
        assert_eq!(history.earlier("two").as_deref(), Some("one"));
        assert_eq!(history.earlier("one"), None);
        assert_eq!(history.later().as_deref(), Some("two"));
        assert_eq!(history.later().as_deref(), Some("new"));
        assert_eq!(history.later(), None);
    }

    #[test]
    fn the_oldest_text_disappears_after_the_limit() {
        let mut history = History::default();
        for number in 0..LIMIT + 2 {
            history.add(number.to_string());
        }
        let mut texts = Vec::new();
        while let Some(text) = history.earlier("") {
            texts.push(text);
        }
        assert_eq!(texts.len(), LIMIT);
        assert_eq!(texts.last().map(String::as_str), Some("2"));
    }
}
