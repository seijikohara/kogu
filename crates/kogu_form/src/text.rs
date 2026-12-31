//! The editors for long texts.

use std::{ops::Range, sync::Arc};

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, ExternalPaths, FocusHandle,
    InteractiveElement as _, IntoElement, ParentElement as _, Styled as _, Subscription, Task,
    Window,
    base::TestSupportExt as _,
    component::{
        ActiveTheme as _, Disableable as _, RopeExt as _,
        highlighter::{Diagnostic, DiagnosticSeverity},
        input::{Editor, EditorState, IndentInline, InputEvent, OutdentInline, Search},
    },
    div,
    prelude::FluentBuilder as _,
};
use kogu_tool::{Field, Input, Kind, Language, Value, format};
use kogu_ui::{
    long_lines::{SEARCH_LINE_LIMIT, has_long_line},
    notices,
    theme::BODY,
};

use crate::{
    Form,
    control::Control,
    form::part,
    frame::{command, drop_target, extent, heading, large_field},
};

/// The longest text with colors, in bytes. The colors of a longer text use much memory.
const COLOR_LIMIT: usize = 1_000_000;
/// The name of a text without a language.
const PLAIN: &str = "text";

pub(crate) struct TextControl {
    pub state: Entity<EditorState>,
    language: Language,
    is_colored: bool,
    /// Whether a line is too long for the search of the editor.
    has_long_line: bool,
    /// The selection that the window shows now.
    selection: Range<usize>,
    /// Reads a dropped file. A newer file or a change of the text cancels the task.
    pub reading: Option<Task<()>>,
    /// The focus of the file in the place of the text.
    pub file_focus: FocusHandle,
    _subscriptions: [Subscription; 2],
}

impl TextControl {
    pub fn focus(&self, place: Option<Range<usize>>, window: &mut Window, cx: &mut App) {
        self.state.update(cx, |state, cx| {
            if let Some(place) = place {
                state.set_selected_range(place, cx);
            }
            state.focus(window, cx);
        });
    }

    pub fn set_wrap(&self, is_on: bool, window: &mut Window, cx: &mut App) {
        self.state
            .update(cx, |state, cx| state.set_soft_wrap(is_on, window, cx));
    }

    /// Replaces the text in one step that the user can undo.
    fn replace(&mut self, text: Arc<str>, window: &mut Window, cx: &mut App) {
        self.set_colors(text.len(), cx);
        self.state.update(cx, |state, cx| {
            state.replace_all(text, window, cx);
        });
        self.limit_search(cx);
    }

    /// Closes the search for a text with a long line, and allows it for all other texts.
    fn limit_search(&mut self, cx: &mut App) {
        let has_long_line = has_long_line(self.state.read(cx).text());
        if self.has_long_line != has_long_line {
            self.has_long_line = has_long_line;
            self.state.update(cx, |state, cx| {
                if has_long_line {
                    state.close_search(cx);
                }
                state.set_searchable(!has_long_line, cx);
            });
        }
    }

    /// Selects the colors for a text with a length in bytes.
    fn set_colors(&mut self, length: usize, cx: &mut App) {
        let is_colored = length <= COLOR_LIMIT;
        if self.is_colored != is_colored {
            self.is_colored = is_colored;
            let name = language_name(self.language, is_colored);
            self.state
                .update(cx, |state, cx| state.set_highlighter(name, cx));
        }
    }

    /// Underlines a wrong part of the text. `None` removes the line.
    pub fn underline(&self, wrong: Option<(Range<usize>, &str)>, cx: &mut App) {
        self.state.update(cx, |state, cx| {
            let text = state.text().clone();
            let Some(diagnostics) = state.diagnostics_mut() else {
                return;
            };
            diagnostics.reset(&text);
            if let Some((place, message)) = wrong {
                let start = text.offset_to_position(place.start);
                let end = text.offset_to_position(place.end);
                let diagnostic = Diagnostic::new(start..end, message.to_owned())
                    .with_severity(DiagnosticSeverity::Error);
                diagnostics.push(diagnostic);
            }
            cx.notify();
        });
    }

    /// Describes the size of the text or of the selection.
    fn describe(&self, cx: &App) -> Option<String> {
        let state = self.state.read(cx);
        let selected = state.selected_text().len_chars();
        let text = state.text();
        if selected > 0 {
            Some(format!("{} selected", format::count(selected, "character")))
        } else if text.len() > 0 {
            let characters = format::count(text.len_chars(), "character");
            let lines = format::count(text.lines_len(), "line");
            Some(format!("{characters}, {lines}"))
        } else {
            None
        }
    }
}

impl Form {
    pub(crate) fn create_text(
        &mut self,
        field: &Field,
        language: Language,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> TextControl {
        let id = field.id;
        let text = self.input.text(id).to_owned();
        let is_colored = text.len() <= COLOR_LIMIT;
        let wraps = self.wraps;
        let state = cx.new(|cx| {
            EditorState::new(window, cx)
                .language(language_name(language, is_colored))
                .line_number(true)
                .folding(false)
                .auto_close(false)
                .soft_wrap(wraps)
                .placeholder(field.hint)
                .default_value(text)
        });
        let subscriptions = [
            cx.subscribe(&state, move |form, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    form.read_text(id, cx);
                }
            }),
            // The editor has no event for a new selection.
            cx.observe(&state, move |form, _, cx| form.follow_selection(id, cx)),
        ];
        let mut control = TextControl {
            state,
            language,
            is_colored,
            has_long_line: false,
            selection: 0..0,
            reading: None,
            file_focus: cx.focus_handle().tab_stop(true),
            _subscriptions: subscriptions,
        };
        control.limit_search(cx);
        control
    }

    pub(crate) fn renew_text(
        &mut self,
        control: &mut TextControl,
        shown: &Field,
        field: &Field,
        before: &Input,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Kind::Text { language } | Kind::Content { language } = field.kind
            && control.language != language
        {
            control.language = language;
            let name = language_name(language, control.is_colored);
            control
                .state
                .update(cx, |state, cx| state.set_highlighter(name, cx));
        }
        if shown.hint != field.hint {
            control.state.update(cx, |state, cx| {
                state.set_placeholder(field.hint, window, cx)
            });
        }
        if self.has_file(field.id) {
            return;
        }
        let text = self.input.text(field.id);
        // During a composition, the editor contains more than the value. Only a comparison
        // with the earlier value shows whether the page replaces the text.
        let is_same = match before.value(field.id) {
            Some(Value::Paths(_) | Value::Picture(_)) => *control.state.read(cx).text() == *text,
            _ => before.text(field.id) == text,
        };
        if !is_same {
            let text = match self.input.value(field.id) {
                Some(Value::Text(text)) => text.clone(),
                _ => text.into(),
            };
            control.reading = None;
            control.replace(text, window, cx);
        }
    }

    pub(crate) fn text_control(&mut self, id: &str) -> Option<&mut TextControl> {
        let index = self.position(id)?;
        match &mut self.controls[index] {
            Control::Text(control) => Some(control),
            _ => None,
        }
    }

    /// Returns whether a file is in the place of the text.
    pub(crate) fn has_file(&self, id: &str) -> bool {
        !self.input.paths(id).is_empty()
    }

    /// Stores the text of an editor after a change.
    fn read_text(&mut self, id: &'static str, cx: &mut Context<Self>) {
        if self.has_file(id) {
            return;
        }
        let Some(control) = self.text_control(id) else {
            return;
        };
        let text = control.state.read(cx).text().clone();
        control.set_colors(text.len(), cx);
        control.limit_search(cx);
        // The page replaced the text, or the change has no effect.
        if text == *self.input.text(id) {
            return;
        }
        if let Some(control) = self.text_control(id) {
            control.reading = None;
        }
        self.change(id, Value::Text(text.to_string().into()), cx);
    }

    fn follow_selection(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(control) = self.text_control(id) {
            let selection = control.state.read(cx).selected_range();
            if control.selection != selection {
                control.selection = selection;
                cx.notify();
            }
        }
    }

    /// Replaces a text for the user. A file in its place disappears.
    pub(crate) fn enter_text(
        &mut self,
        id: &'static str,
        text: Arc<str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(control) = self.text_control(id) {
            control.reading = None;
            control.replace(text.clone(), window, cx);
            self.change(id, Value::Text(text), cx);
        }
    }

    fn paste(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let text = cx.read_from_clipboard().and_then(|item| item.text());
        match text.filter(|text| !text.is_empty()) {
            Some(text) => {
                self.enter_text(id, text.into(), window, cx);
                self.go_to(id, None, window, cx);
            }
            None => notices::inform("The clipboard has no text", "", window, cx),
        }
    }

    fn clear(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.enter_text(id, "".into(), window, cx);
        self.go_to(id, None, window, cx);
    }

    /// Removes the file, and shows the text that the editor had before it.
    pub(crate) fn remove_file(
        &mut self,
        id: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(control) = self.text_control(id) {
            let text = control.state.read(cx).value();
            self.change(id, Value::Text(text.into()), cx);
            self.go_to(id, None, window, cx);
        }
    }

    pub(crate) fn render_text(
        &self,
        field: &Field,
        control: &TextControl,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = field.id;
        let is_content = matches!(field.kind, Kind::Content { .. });
        let has_file = self.has_file(id);
        let is_empty = control.state.read(cx).text().len() == 0;
        let open = command(part(id, "open"), "Open…")
            .tooltip("Select a file")
            .on_click(cx.listener(move |form, _, window, cx| form.choose(id, window, cx)));
        let paste = command(part(id, "paste"), "Paste")
            .tooltip("Replace the text with the clipboard")
            .on_click(cx.listener(move |form, _, window, cx| form.paste(id, window, cx)));
        let clear = command(part(id, "clear"), "Clear")
            .disabled(is_empty)
            .on_click(cx.listener(move |form, _, window, cx| form.clear(id, window, cx)));
        let info = control.describe(cx).filter(|_| !has_file);
        let content = if has_file {
            self.render_file(field, &control.file_focus, cx)
        } else {
            div()
                .id(part(id, "editor"))
                .test_support()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                // Tab moves the focus, so the keyboard can leave the editor. ⌘] and ⌘[
                // still change the indentation.
                .capture_action(|_: &IndentInline, window: &mut Window, cx: &mut App| {
                    window.focus_next(cx);
                    cx.stop_propagation();
                })
                .capture_action(|_: &OutdentInline, window: &mut Window, cx: &mut App| {
                    window.focus_prev(cx);
                    cx.stop_propagation();
                })
                .when(control.has_long_line, |this| {
                    this.on_action(|_: &Search, window: &mut Window, cx: &mut App| {
                        notices::inform(no_search(), "", window, cx);
                    })
                })
                .child(
                    Editor::new(&control.state)
                        .flex_1()
                        .aria_label(field.label)
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_size(BODY),
                )
                .into_any_element()
        };
        large_field(id)
            .on_drop(cx.listener(move |form, paths: &ExternalPaths, window, cx| {
                form.receive(id, paths.paths().to_vec(), window, cx);
            }))
            .child(
                heading(field.label)
                    .when(is_content, |this| this.child(open))
                    .child(paste)
                    .when(!has_file, |this| this.child(clear))
                    .children(info.map(|info| extent(id, info, cx))),
            )
            .child(content)
            .children(self.render_notes(field, cx))
            .child(drop_target(id, cx))
            .into_any_element()
    }
}

/// Explains why ⌘F does nothing.
fn no_search() -> String {
    let limit = format::count(SEARCH_LINE_LIMIT, "character");
    format!("The search is not available for a text with a line of more than {limit}.")
}

/// Returns the name that the editor knows for a language.
fn language_name(language: Language, is_colored: bool) -> &'static str {
    match language {
        Language::Plain => PLAIN,
        _ if !is_colored => PLAIN,
        // The editor also finds a language by the extension of its files.
        _ => language.extension(),
    }
}
