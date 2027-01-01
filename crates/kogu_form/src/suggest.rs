//! The texts that a field with one line offers.

use gpui_kit::{
    App, AppContext as _, Context, Entity, ParentElement as _, SharedString, Styled as _, Task,
    Window,
    component::{
        ActiveTheme as _, IndexPath,
        input::InputState,
        list::{ListDelegate, ListItem, ListState},
    },
};
use kogu_ui::theme::BODY;

/// The list below a field.
pub(crate) type SuggestionList = Entity<ListState<Suggestions>>;

pub(crate) struct Suggestions {
    state: Entity<InputState>,
    texts: &'static [&'static str],
    /// The texts that contain the entered text.
    found: Vec<&'static str>,
    selected: Option<IndexPath>,
}

impl Suggestions {
    /// Creates the list for a field. Returns `None` for a field without suggestions.
    pub fn create(
        state: &Entity<InputState>,
        texts: &'static [&'static str],
        window: &mut Window,
        cx: &mut App,
    ) -> Option<SuggestionList> {
        let suggestions = Self {
            state: state.clone(),
            texts,
            found: Vec::new(),
            selected: None,
        };
        (!texts.is_empty()).then(|| cx.new(|cx| ListState::new(suggestions, window, cx)))
    }
}

/// Returns the texts that contain a part of a word. Texts with the part at the start are
/// first. A text that the user completed is not in the result.
fn find(texts: &[&'static str], part: &str) -> Vec<&'static str> {
    let part = part.trim().to_lowercase();
    let mut found: Vec<_> = texts
        .iter()
        .filter_map(|text| {
            let position = text.to_lowercase().find(&part)?;
            (text.to_lowercase() != part).then_some((position > 0, *text))
        })
        .collect();
    found.sort_by_key(|(is_later, _)| *is_later);
    found.into_iter().map(|(_, text)| text).collect()
}

impl ListDelegate for Suggestions {
    type Item = ListItem;

    fn perform_search(
        &mut self,
        part: &str,
        _: &mut Window,
        _: &mut Context<ListState<Self>>,
    ) -> Task<()> {
        self.found = find(self.texts, part);
        Task::ready(())
    }

    fn items_count(&self, _: usize, _: &App) -> usize {
        self.found.len()
    }

    fn item_accessibility_label(&self, index: IndexPath, _: &App) -> Option<SharedString> {
        self.found.get(index.row).map(|text| (*text).into())
    }

    fn render_item(
        &mut self,
        index: IndexPath,
        _: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Option<ListItem> {
        let text = self.found.get(index.row)?;
        let item = ListItem::new(index.row)
            .font_family(cx.theme().mono_font_family.clone())
            .text_size(BODY)
            .child(*text);
        Some(item)
    }

    fn set_selected_index(
        &mut self,
        index: Option<IndexPath>,
        _: &mut Window,
        _: &mut Context<ListState<Self>>,
    ) {
        self.selected = index;
    }

    fn confirm(&mut self, _: bool, window: &mut Window, cx: &mut Context<ListState<Self>>) {
        if let Some(text) = self.selected.and_then(|index| self.found.get(index.row)) {
            self.state
                .update(cx, |state, cx| state.replace_all(*text, window, cx));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::find;

    #[test]
    fn a_text_with_the_part_at_the_start_is_first() {
        let texts = ["X-Accept", "Accept", "Accept-Language", "Host"];
        assert_eq!(
            find(&texts, "accept-"),
            ["Accept-Language"],
            "the case has no effect"
        );
        assert_eq!(
            find(&texts, " acc"),
            ["Accept", "Accept-Language", "X-Accept"]
        );
        assert_eq!(find(&texts, "HOST"), [""; 0], "the text is complete");
        assert_eq!(find(&texts, ""), texts.map(|text| text).to_vec());
    }
}
