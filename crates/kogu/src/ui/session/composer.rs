//! The field for the texts that the user sends.

use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Styled as _, Window,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{InputEvent, MoveDown, MoveUp, Textarea, TextareaState},
        v_flex,
    },
    div,
};
use kogu_tool::Problem;
use kogu_ui::{assets::IconName, theme::BODY};

use super::{SessionView, history::History, render::problem_line};
use crate::{
    actions::{RunTool, WINDOW_CONTEXT, dispatch},
    runner::failure,
    work::{self, Panicked},
};

/// The heights of the field, in lines.
const LINES: (usize, usize) = (1, 8);

/// The text that the user edits, and the sent ones.
pub struct Composer {
    text: Entity<TextareaState>,
    history: History,
    is_sending: bool,
    /// The reason why the last text did not leave.
    problem: Option<Problem>,
}

impl Composer {
    pub fn new(window: &mut Window, cx: &mut Context<SessionView>) -> Self {
        let text = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(LINES.0, LINES.1)
                .placeholder("Type a message")
        });
        Self {
            text,
            history: History::default(),
            is_sending: false,
            problem: None,
        }
    }

    pub fn text(&self) -> &Entity<TextareaState> {
        &self.text
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<SessionView>) {
        self.text.update(cx, |text, cx| text.focus(window, cx));
    }
}

impl SessionView {
    pub fn composer(&self) -> &Composer {
        &self.composer
    }

    pub(super) fn handle_text(
        &mut self,
        _: Entity<TextareaState>,
        event: &InputEvent,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, InputEvent::Change) {
            // The button is only active for a text.
            cx.notify();
        }
    }

    /// Sends the text. A text that did not leave stays in the field.
    pub(super) fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.composer.text.read(cx).value().to_string();
        let Some(connection) = &self.connection else {
            return;
        };
        if text.is_empty() || self.composer.is_sending {
            return;
        }
        self.composer.is_sending = true;
        self.composer.problem = None;
        let send = work::perform(connection.sender(text.clone()), cx);
        cx.spawn_in(window, async move |this, cx| {
            let result = send.await;
            // The window can be closed.
            let _ = this.update_in(cx, |this, window, cx| {
                let result = result.unwrap_or_else(|Panicked| Err(failure(this.tool.as_ref())));
                this.finish_send(text, result, window, cx);
            });
        })
        .detach();
        cx.notify();
    }

    fn finish_send(
        &mut self,
        text: String,
        result: Result<(), Problem>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.composer.is_sending = false;
        match result {
            Ok(()) => {
                // The user can type the next text while the last one leaves.
                if self.composer.text.read(cx).value() == text.as_str() {
                    self.set_text(String::new(), window, cx);
                }
                self.composer.history.add(text);
            }
            Err(problem) => self.composer.problem = Some(problem),
        }
        self.check_end(window, cx);
        cx.notify();
    }

    fn set_text(&self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.composer.text.update(cx, |state, cx| {
            let end = text.len();
            state.set_value(text, window, cx);
            state.set_selected_range(end..end, cx);
        });
    }

    /// Shows the text that the user sent before. In a text with several lines, the key
    /// moves the caret first.
    fn recall_earlier(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.composer.text.read(cx);
        if state.cursor_position().line > 0 || state.is_composing() {
            return;
        }
        let present = state.value();
        if let Some(text) = self.composer.history.earlier(&present) {
            cx.stop_propagation();
            self.set_text(text, window, cx);
        }
    }

    fn recall_later(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.composer.text.read(cx);
        let last = state.value().matches('\n').count();
        if (state.cursor_position().line as usize) < last || state.is_composing() {
            return;
        }
        if let Some(text) = self.composer.history.later() {
            cx.stop_propagation();
            self.set_text(text, window, cx);
        }
    }

    pub(super) fn render_composer(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let is_empty = self.composer.text.read(cx).value().is_empty();
        let field = Textarea::new(&self.composer.text)
            .aria_label("Message")
            .font_family(theme.mono_font_family.clone())
            .text_size(BODY);
        v_flex()
            .id("composer")
            .flex_none()
            .gap_2()
            .px_4()
            .py_3()
            .border_t_1()
            .border_color(theme.border)
            // The editor uses the keys for other commands.
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let key = &event.keystroke;
                if key.key == "enter" && key.modifiers.platform {
                    cx.stop_propagation();
                    this.send(window, cx);
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveUp, window, cx| {
                this.recall_earlier(window, cx);
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, window, cx| {
                this.recall_later(window, cx);
            }))
            .child(
                h_flex()
                    .items_end()
                    .gap_2()
                    .child(div().flex_1().min_w_0().child(field))
                    .child(
                        Button::new("send")
                            .primary()
                            .small()
                            .icon(IconName::Send)
                            .label("Send")
                            .disabled(is_empty)
                            .loading(self.composer.is_sending)
                            .tooltip_with_action("Send the message", &RunTool, Some(WINDOW_CONTEXT))
                            .on_click(dispatch(RunTool)),
                    ),
            )
            .children(
                self.composer
                    .problem
                    .as_ref()
                    .map(|problem| problem_line("send-problem", problem, cx)),
            )
            .into_any_element()
    }
}
