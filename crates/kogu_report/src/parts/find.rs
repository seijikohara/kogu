//! The search in a large text. The search of the editor would block the window.
//!
//! The view of each part with a large text can have a [`Find`] above its editor.

use std::{ops::Range, rc::Rc, sync::Arc};

use gpui_kit::{
    App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Task, Window,
    base::TestTextExt as _,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _, h_flex,
        input::{EditorState, Enter, Escape, Input, InputEvent, InputState},
    },
    div,
};
use kogu_tool::{Marks, Text, format};
use kogu_ui::{
    assets::IconName,
    elements::{caption, icon_button, quiet_icon},
};
use regex::RegexBuilder;

use crate::section::PartOf;

/// A part with a text. The search in the background shares it instead of a copy.
pub trait Source: Send + Sync {
    fn text(&self) -> &str;
}

impl Source for PartOf<Text> {
    fn text(&self) -> &str {
        &self.content
    }
}

impl Source for PartOf<Marks> {
    fn text(&self) -> &str {
        &self.content
    }
}

type OnClose = Rc<dyn Fn(&mut Window, &mut App)>;

pub struct Find {
    source: Arc<dyn Source>,
    editor: Entity<EditorState>,
    on_close: OnClose,
    input: Entity<InputState>,
    /// `None` without a query and during a search.
    matches: Option<Arc<[Range<usize>]>>,
    current: usize,
    /// A new search replaces the task, so an old result cannot arrive late.
    task: Option<Task<()>>,
    _subscription: Subscription,
}

/// Returns the parts that are equal to the query without a difference between small and
/// capital letters.
fn find_all(text: &str, query: &str) -> Vec<Range<usize>> {
    let pattern = RegexBuilder::new(&regex::escape(query))
        .case_insensitive(true)
        .build();
    // A pattern without operators fails only if it is too long.
    pattern.map_or_else(
        |_| Vec::new(),
        |pattern| pattern.find_iter(text).map(|found| found.range()).collect(),
    )
}

impl Find {
    pub fn new(
        source: impl Source + 'static,
        editor: Entity<EditorState>,
        on_close: impl Fn(&mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Find"));
        let subscription = cx.subscribe(&input, |this, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.search(cx);
            }
        });
        Self {
            source: Arc::new(source),
            editor,
            on_close: Rc::new(on_close),
            input,
            matches: None,
            current: 0,
            task: None,
            _subscription: subscription,
        }
    }

    pub fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        let query = self.input.read(cx).value();
        self.matches = None;
        self.current = 0;
        self.task = (!query.is_empty()).then(|| {
            let source = self.source.clone();
            let search = cx.background_spawn(async move { find_all(source.text(), &query).into() });
            cx.spawn(async move |this, cx| {
                let matches: Arc<[Range<usize>]> = search.await;
                // The user can close the search before its end.
                let _ = this.update(cx, |this, cx| {
                    this.matches = Some(matches);
                    this.task = None;
                    this.select(0, cx);
                });
            })
        });
        cx.notify();
    }

    /// Selects a match in the editor, which scrolls to it.
    fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        self.current = index;
        let range = self
            .matches
            .as_ref()
            .and_then(|matches| matches.get(index).cloned());
        if let Some(range) = range {
            self.editor
                .update(cx, |editor, cx| editor.set_selected_range(range, cx));
        }
        cx.notify();
    }

    fn step(&mut self, is_forward: bool, cx: &mut Context<Self>) {
        let count = self.matches.as_ref().map_or(0, |matches| matches.len());
        if count > 0 {
            let distance = if is_forward { 1 } else { count - 1 };
            self.select((self.current + distance) % count, cx);
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let on_close = self.on_close.clone();
        // The owner of the search removes it, so its update must be complete.
        window.defer(cx, move |window, cx| on_close(window, cx));
    }

    fn state(&self) -> SharedString {
        match &self.matches {
            Some(matches) if matches.is_empty() => "No matches".into(),
            Some(matches) => {
                let number = |number: usize| format::number(number as u64);
                format!("{} of {}", number(self.current + 1), number(matches.len())).into()
            }
            None if self.task.is_some() => "Searching…".into(),
            None => SharedString::default(),
        }
    }
}

impl Render for Find {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let has_matches = self
            .matches
            .as_ref()
            .is_some_and(|matches| !matches.is_empty());
        let state = self.state();
        h_flex()
            .id("find")
            .flex_none()
            .gap_1()
            .pl_4()
            .pr_2()
            .py_1()
            .border_b_1()
            .border_color(cx.theme().border)
            .on_action(cx.listener(|this, action: &Enter, _, cx| {
                this.step(!action.shift, cx);
            }))
            .on_action(cx.listener(|this, _: &Escape, window, cx| this.close(window, cx)))
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.input)
                        .small()
                        .prefix(quiet_icon(IconName::Search, cx))
                        .aria_label("Find in the text"),
                ),
            )
            .child(
                caption(state.clone(), cx)
                    .flex_none()
                    .px_2()
                    .test_text(state),
            )
            .child(
                icon_button("previous", IconName::ArrowUp, "Previous match")
                    .disabled(!has_matches)
                    .on_click(cx.listener(|this, _, _, cx| this.step(false, cx))),
            )
            .child(
                icon_button("next", IconName::ArrowDown, "Next match")
                    .disabled(!has_matches)
                    .on_click(cx.listener(|this, _, _, cx| this.step(true, cx))),
            )
            .child(
                icon_button("close", IconName::X, "Close the search")
                    .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_ignores_the_difference_between_small_and_capital_letters() {
        assert_eq!(find_all("Ab aB. äÄ", "ab"), [0..2, 3..5]);
        assert_eq!(find_all("Ab aB. äÄ", "Ä"), [7..9, 9..11]);
        // The query is a text, not a pattern.
        assert_eq!(find_all("a.b.", "."), [1..2, 3..4]);
        assert_eq!(find_all("aaaa", "aa"), [0..2, 2..4]);
    }
}
