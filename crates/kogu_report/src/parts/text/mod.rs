//! A text in an editor that the user cannot change.

mod find;

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, SharedString, Styled as _, Window,
    base::{TestSupportExt as _, TestTextExt as _},
    canvas,
    component::{
        ActiveTheme as _,
        button::Button,
        input::{Copy, Editor, EditorState, RopeExt as _, Search},
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use kogu_tool::{Language, Text, format};
use kogu_ui::{assets::IconName, elements::icon_button, theme::BODY};

use self::find::Find;
use super::facts::HIDDEN;
use crate::{
    actions::{copy_button, copy_text, save, save_button, use_button},
    section::{Content as _, Header, Host, PartOf, Section},
    view::text_name,
};

/// A longer text has no colors, and its search runs in the background. The unit is bytes.
const LARGE_TEXT: usize = 1_000_000;
/// A large text with a longer line continues in the next row. The unit is bytes.
const LONG_LINE: usize = 100_000;
/// The height of a line as a part of the text size. The editor uses the same value.
const LINE_HEIGHT: f32 = 1.5;
/// The padding of the editor and the horizontal scroll bar.
const EXTRA_HEIGHT: Pixels = px(24.);

pub struct TextSection {
    text: PartOf<Text>,
    host: Host,
    /// A hidden secret has no editor, so VoiceOver cannot read it.
    editor: Option<Entity<EditorState>>,
    /// The search in a large text. The editor searches in other texts.
    find: Option<Entity<Find>>,
    is_wrapped: bool,
    /// The number of lines on the screen without scrolling, from the last drawing.
    rows: usize,
}

impl Section for TextSection {
    type Content = Text;
    const IS_LARGE: bool = true;

    fn new(text: PartOf<Text>, host: Host, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            text,
            host,
            editor: None,
            find: None,
            is_wrapped: true,
            rows: 1,
        };
        if !this.text.is_secret {
            this.create_editor(window, cx);
        }
        this
    }

    fn update(&mut self, text: PartOf<Text>, window: &mut Window, cx: &mut Context<Self>) {
        let old = std::mem::replace(&mut self.text, text);
        // A text that becomes a secret must disappear.
        if self.text.is_secret && !old.is_secret {
            self.editor = None;
            self.find = None;
        }
        cx.notify();
        let Some(editor) = self.editor.clone() else {
            if !self.text.is_secret {
                self.create_editor(window, cx);
            }
            return;
        };
        if old.content == self.text.content && old.language == self.text.language {
            return;
        }
        let position = editor.read(cx).scroll_offset();
        if is_large(&old) || is_large(&self.text) {
            // The replacement of a large text is slower than a new editor.
            let had_focus = gpui_kit::Focusable::focus_handle(&editor, cx).is_focused(window);
            let editor = self.create_editor(window, cx);
            if had_focus {
                editor.update(cx, |editor, cx| editor.focus(window, cx));
            }
        } else {
            editor.update(cx, |editor, cx| {
                editor.set_value(self.text.content.as_str(), window, cx);
                if old.language != self.text.language {
                    editor.set_highlighter(highlighter(&self.text), cx);
                }
            });
            self.measure(cx);
        }
        if let Some(editor) = &self.editor {
            editor.update(cx, |editor, cx| editor.set_scroll_offset(position, cx));
        }
    }

    fn header(&self, _: &mut Window, cx: &mut Context<Self>) -> Header {
        let name = text_name(&self.text.title);
        let mut actions = Vec::new();
        if self.text.is_secret {
            actions.push(self.render_eye(name, cx).into_any_element());
        }
        let copy = copy_button(name).on_click(cx.listener(|this, _, window, cx| {
            let text = &*this.text;
            copy_text(
                &text.content,
                text_name(&text.title),
                text.is_secret,
                window,
                cx,
            );
        }));
        let save = save_button(name).on_click(cx.listener(|this, _, window, cx| {
            let text = this.text.clone();
            let name = format!("{}.{}", text.file_name, text.language.extension());
            save(
                &name,
                text.is_secret,
                move || text.content.clone(),
                window,
                cx,
            );
        }));
        let use_text = use_button(name).on_click(cx.listener(|this, _, _, cx| {
            this.host
                .use_text(this.text.content.as_str(), this.text.is_secret, cx);
        }));
        actions.extend([copy, save, use_text].map(IntoElement::into_any_element));
        Header {
            title: self.text.title(),
            info: self.info(cx),
            actions,
        }
    }

    fn content_height(&self, window: &Window, _: &App) -> Pixels {
        let line_height = BODY.to_pixels(window.rem_size()) * LINE_HEIGHT;
        line_height.ceil() * self.rows as f32 + EXTRA_HEIGHT
    }

    fn set_wrap(&mut self, is_on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.is_wrapped = is_on;
        if let Some(editor) = self.editor.as_ref().filter(|_| can_wrap(&self.text)) {
            editor.update(cx, |editor, cx| editor.set_soft_wrap(is_on, window, cx));
        }
    }
}

fn is_large(text: &Text) -> bool {
    text.content.len() > LARGE_TEXT
}

/// Reports if the lines of a text can continue in the next row.
///
/// The editor measures the complete text before the first drawing of continued lines. A large
/// text thus continues only for a long line, because the editor draws each line completely.
fn can_wrap(text: &Text) -> bool {
    !is_large(text) || text.content.lines().any(|line| line.len() > LONG_LINE)
}

/// Returns the name of the language for the editor. The editor accepts extensions.
fn highlighter(text: &Text) -> &'static str {
    match text.language {
        Language::Plain => "text",
        _ if is_large(text) => "text",
        language => language.extension(),
    }
}

impl TextSection {
    fn create_editor(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<EditorState> {
        let text = self.text.clone();
        let is_large = is_large(&text);
        let is_wrapped = self.is_wrapped && can_wrap(&text);
        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .language(highlighter(&text))
                .line_number(true)
                .soft_wrap(is_wrapped)
                .searchable(!is_large)
                // The tab key moves the focus, because the user cannot change the text.
                .indent_with_tab(false)
                .active_line_only_when_focused(true)
                .placeholder("The text is empty")
                .default_value(text.content.clone())
        });
        if text.is_secret {
            // A copy with the menu has no mark for clipboard managers.
            editor.update(cx, |editor, _| editor.set_context_menu_enabled(false));
        }
        self.editor = Some(editor.clone());
        self.find = None;
        self.measure(cx);
        editor
    }

    /// Estimates the height before the first drawing of a new text.
    fn measure(&mut self, cx: &App) {
        if let Some(editor) = &self.editor {
            self.rows = editor.read(cx).text().lines_len().max(1);
        }
    }

    fn info(&self, cx: &App) -> SharedString {
        // The size of a hidden password is a part of the secret.
        let Some(editor) = &self.editor else {
            return SharedString::default();
        };
        let content = &self.text.content;
        let has_open_line = !content.is_empty() && !content.ends_with('\n');
        let ends = editor.read(cx).text().lines_len().saturating_sub(1);
        let lines = ends + usize::from(has_open_line);
        let size = format::bytes(content.len() as u64);
        format!("{size}, {}", format::count(lines, "line")).into()
    }

    fn render_eye(&self, name: &str, cx: &Context<Self>) -> Button {
        let (icon, verb) = if self.editor.is_some() {
            (IconName::EyeOff, "Hide")
        } else {
            (IconName::Eye, "Show")
        };
        icon_button("reveal", icon, format!("{verb} {name}")).on_click(cx.listener(
            |this, _, window, cx| {
                if this.editor.take().is_none() {
                    this.create_editor(window, cx);
                } else {
                    this.find = None;
                    this.rows = 1;
                }
                cx.notify();
            },
        ))
    }

    /// Opens the search in a large text.
    fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.clone() else {
            return;
        };
        let find = match &self.find {
            Some(find) => find.clone(),
            None => {
                let section = cx.weak_entity();
                let text = self.text.clone();
                let find = cx.new(|cx| Find::new(text, editor, section, window, cx));
                self.find = Some(find.clone());
                find
            }
        };
        find.update(cx, |find, cx| find.focus(window, cx));
        cx.notify();
    }

    fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find = None;
        if let Some(editor) = &self.editor {
            editor.update(cx, |editor, cx| editor.focus(window, cx));
        }
        cx.notify();
    }

    fn copy_selection(&mut self, _: &Copy, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.as_ref().filter(|_| self.text.is_secret) else {
            cx.propagate();
            return;
        };
        cx.stop_propagation();
        let selection = editor.read(cx).selected_value();
        if !selection.is_empty() {
            copy_text(&selection, text_name(&self.text.title), true, window, cx);
        }
    }

    fn render_editor(&self, editor: &Entity<EditorState>, cx: &Context<Self>) -> AnyElement {
        let section = cx.weak_entity();
        let (state, rows) = (editor.clone(), self.rows);
        // The number of rows is known only after the layout of the editor.
        let follow_rows = canvas(
            move |_, _, cx| {
                let count = state.read(cx).display_map().wrap_row_count().max(1);
                if count != rows {
                    // A change during the drawing would not draw the window again.
                    cx.defer(move |cx| {
                        let _ = section.update(cx, |this, cx| {
                            this.rows = count;
                            cx.notify();
                        });
                    });
                }
            },
            |_, _, _, _| {},
        );
        let label = if self.text.title.is_empty() {
            "Text".into()
        } else {
            self.text.title()
        };
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                Editor::new(editor)
                    .readonly(true)
                    .appearance(false)
                    .bordered(false)
                    .h_full()
                    .text_size(BODY)
                    .aria_label(label),
            )
            .child(follow_rows.absolute().size_0())
            .into_any_element()
    }
}

impl Render for TextSection {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match &self.editor {
            Some(editor) => self.render_editor(editor, cx),
            None => div()
                .px_4()
                .py_2()
                .text_size(BODY)
                .text_color(cx.theme().muted_foreground)
                .child(HIDDEN)
                .test_text(HIDDEN)
                .into_any_element(),
        };
        v_flex()
            .id("text")
            .test_support()
            .size_full()
            .capture_action(cx.listener(Self::copy_selection))
            .when(is_large(&self.text), |this| {
                this.on_action(cx.listener(|this, _: &Search, window, cx| {
                    this.open_find(window, cx);
                }))
            })
            .children(self.find.clone())
            .child(content)
    }
}
