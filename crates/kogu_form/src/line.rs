//! The texts with one line, and the hidden texts.

use std::ops::Range;

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement as _,
    ParentElement as _, Styled as _, Subscription, Window,
    component::{
        ActiveTheme as _, Sizable as _,
        input::{
            Copy, Cut, Input as InputBox, InputContentType, InputEvent, InputState, Paste,
            SelectAll,
        },
    },
    div,
    prelude::FluentBuilder as _,
};
use kogu_tool::{Field, Input, Kind, Value};
use kogu_ui::{assets::IconName, elements::icon_button, theme::BODY};

use crate::{
    Form,
    form::part,
    frame::{small_field, title},
    suggest::{SuggestionList, Suggestions},
};

pub(crate) struct LineControl {
    state: Entity<InputState>,
    list: Option<SuggestionList>,
    _subscription: Subscription,
}

impl LineControl {
    pub fn focus(&self, place: Option<Range<usize>>, window: &mut Window, cx: &mut App) {
        self.state.update(cx, |state, cx| {
            if let Some(place) = place {
                state.set_selected_range(place, cx);
            }
            state.focus(window, cx);
        });
    }
}

impl Form {
    pub(crate) fn create_line(
        &mut self,
        field: &Field,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> LineControl {
        let id = field.id;
        let text = self.input.text(id).to_owned();
        let state = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(field.kind == Kind::Secret)
                .placeholder(field.hint)
                .default_value(text)
        });
        let subscription = cx.subscribe(&state, move |form, state, event, cx| {
            if matches!(event, InputEvent::Change) {
                let text = state.read(cx).value().to_string();
                form.change(id, Value::Text(text), cx);
            }
        });
        let list = Suggestions::create(&state, field.suggestions, window, cx);
        self.adopt_line(id, &state, cx);
        LineControl {
            state,
            list,
            _subscription: subscription,
        }
    }

    pub(crate) fn renew_line(
        &mut self,
        control: &mut LineControl,
        shown: &Field,
        field: &Field,
        before: &Input,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if shown.hint != field.hint {
            control.state.update(cx, |state, cx| {
                state.set_placeholder(field.hint, window, cx);
            });
        }
        if shown.suggestions != field.suggestions {
            control.list = Suggestions::create(&control.state, field.suggestions, window, cx);
        }
        // During a composition, the editor contains more than the value.
        let text = self.input.text(field.id);
        if before.text(field.id) != text {
            let text = text.to_owned();
            control
                .state
                .update(cx, |state, cx| state.replace_all(text, window, cx));
            self.adopt_line(field.id, &control.state, cx);
        }
    }

    /// Stores the text as the editor contains it. An editor with one line removes the line
    /// breaks of a value from the page.
    fn adopt_line(&mut self, id: &'static str, state: &Entity<InputState>, cx: &App) {
        let text = state.read(cx).value();
        if text != self.input.text(id) {
            self.input.set(id, Value::Text(text.to_string()));
        }
    }

    pub(crate) fn render_line(
        &self,
        field: &Field,
        control: &LineControl,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let editor = InputBox::new(&control.state)
            .id(field.id)
            .aria_label(field.label)
            .small()
            .font_family(cx.theme().mono_font_family.clone())
            .text_size(BODY)
            .when_some(control.list.as_ref(), InputBox::list);
        let editor = if field.kind == Kind::Secret {
            render_secret(field, control, editor, cx)
        } else {
            editor.into_any_element()
        };
        Self::submits_on_return(small_field(field.id), cx)
            .child(title(field.label))
            .child(editor)
            .children(self.render_notes(field, cx))
            .into_any_element()
    }
}

/// Adds the button that shows a hidden text. The text never gets into the clipboard,
/// because other apps read it there.
fn render_secret(
    field: &Field,
    control: &LineControl,
    editor: InputBox,
    cx: &mut Context<Form>,
) -> AnyElement {
    let (icon, label) = if control.state.read(cx).presentation().is_masked() {
        (IconName::Eye, "Show the text")
    } else {
        (IconName::EyeOff, "Hide the text")
    };
    let state = control.state.clone();
    let show = icon_button(part(field.id, "show"), icon, label)
        .xsmall()
        .on_click(cx.listener(move |_, _, window, cx| {
            state.update(cx, |state, cx| state.toggle_masked(window, cx));
            cx.notify();
        }));
    let editor = editor
        // VoiceOver does not read the text.
        .content_type(InputContentType::Password)
        .context_menu(|menu, _, _| {
            menu.menu("Paste", Box::new(Paste))
                .menu("Select all", Box::new(SelectAll))
        })
        .suffix(show);
    div()
        .capture_action(|_: &Copy, _, cx: &mut App| cx.stop_propagation())
        .capture_action(|_: &Cut, _, cx: &mut App| cx.stop_propagation())
        .child(editor)
        .into_any_element()
}
