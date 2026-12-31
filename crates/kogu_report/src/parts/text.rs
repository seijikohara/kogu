//! A text in an editor that the user cannot change.

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, SharedString, Styled as _, Window,
    base::{TestSupportExt as _, TestTextExt as _},
    component::{
        ActiveTheme as _,
        button::Button,
        input::{Copy, EditorState, Search},
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
};
use kogu_tool::{Language, Text};
use kogu_ui::{assets::IconName, elements::icon_button, theme::BODY};

use super::{
    facts::HIDDEN,
    find::Find,
    viewer::{self, Shown},
};
use crate::{
    actions::{copy_button, copy_text, save, save_button, use_button},
    section::{Content as _, Findable, Header, Host, PartOf, Section},
    view::text_name,
};

pub struct TextSection {
    text: PartOf<Text>,
    host: Host,
    /// A hidden secret has no editor, so VoiceOver cannot read it.
    editor: Option<Entity<EditorState>>,
    /// The part of the text in the editor.
    shown: Shown,
    /// The search in a text for which the search of the editor is too slow.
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
            // A hidden text and a small text are complete.
            shown: Shown::default(),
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
            self.shown = Shown::default();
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
        if self.shown.needs_find() || Shown::new(&self.text.content).needs_find() {
            // The replacement of a large text is slower than a new editor, and the search
            // changes its place.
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
            save(
                &text.save_name(),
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

    fn content_height(&self, window: &Window, cx: &App) -> Pixels {
        viewer::height(self.rows, window) + self.shown.note_height(cx)
    }

    fn findable(&self, _: &App) -> Option<Findable> {
        // The number of the matches would tell a part of a hidden secret.
        self.editor.is_some().then_some(Findable::Text)
    }

    fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shown.needs_find() {
            self.open_find(window, cx);
        } else if let Some(editor) = &self.editor {
            viewer::find(editor, window, cx);
        }
    }

    fn set_wrap(&mut self, is_on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.is_wrapped = is_on;
        if let Some(editor) = &self.editor {
            viewer::set_wrap(editor, &self.text.content, self.shown, is_on, window, cx);
        }
    }
}

/// Returns the name of the language for the editor. The editor accepts extensions.
fn highlighter(text: &Text) -> &'static str {
    match text.language {
        Language::Plain => "text",
        _ if viewer::is_large(&text.content) => "text",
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
        let language = highlighter(&text);
        let shown = Shown::new(&text.content);
        let editor = viewer::create(&text.content, shown, language, self.is_wrapped, window, cx);
        self.shown = shown;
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
            self.rows = viewer::lines(editor, cx);
        }
    }

    fn info(&self, cx: &App) -> SharedString {
        // The size of a hidden password is a part of the secret.
        self.editor
            .as_ref()
            .map(|editor| viewer::info(&self.text.content, self.shown, editor, cx))
            .unwrap_or_default()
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
                    this.shown = Shown::default();
                    this.rows = 1;
                }
                cx.notify();
            },
        ))
    }

    /// Opens the search above the editor.
    fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.clone() else {
            return;
        };
        let find = match &self.find {
            Some(find) => find.clone(),
            None => {
                let section = cx.weak_entity();
                let on_close = move |window: &mut Window, cx: &mut App| {
                    // A view without the section has no search.
                    let _ = section.update(cx, |this, cx| this.close_find(window, cx));
                };
                let (text, shown) = (self.text.clone(), self.shown);
                let find = cx.new(|cx| Find::new(text, shown, editor, on_close, window, cx));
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
        let text = &*self.text;
        let name = text_name(&text.title);
        let Some(editor) = &self.editor else {
            cx.propagate();
            return;
        };
        if self.shown.is_all_selected(editor, window, cx) {
            cx.stop_propagation();
            copy_text(&text.content, name, text.is_secret, window, cx);
        } else if text.is_secret {
            cx.stop_propagation();
            let selection = editor.read(cx).selected_value();
            if !selection.is_empty() {
                copy_text(&selection, name, true, window, cx);
            }
        } else {
            cx.propagate();
        }
    }

    fn render_editor(&self, editor: &Entity<EditorState>, cx: &Context<Self>) -> AnyElement {
        let section = cx.weak_entity();
        let follow_rows = viewer::follow_rows(editor, self.rows, move |rows, cx| {
            // The update fails only without the section.
            let _ = section.update(cx, |this, cx| {
                this.rows = rows;
                cx.notify();
            });
        });
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(viewer::render(editor, &self.text.title))
            .child(follow_rows)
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
            .when(self.shown.needs_find(), |this| {
                this.on_action(cx.listener(|this, _: &Search, window, cx| {
                    this.open_find(window, cx);
                }))
            })
            .children(self.shown.render_note(&self.text.content, cx))
            .children(self.find.clone())
            .child(content)
    }
}
