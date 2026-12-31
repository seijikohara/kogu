//! The state of a field in the window.

use std::{mem, ops::Range};

use gpui_kit::{App, Context, FocusHandle, Window};
use kogu_tool::{Choice, Field, Input, Kind};

use crate::{
    Form,
    choice::{ListControl, SegmentControl, has_segments, position},
    line::LineControl,
    number::NumberControl,
    pairs::PairsControl,
    paths::PathsControl,
    text::TextControl,
};

/// The state that a field keeps between two drawings.
pub(crate) enum Control {
    Text(TextControl),
    Line(LineControl),
    Segments {
        choices: &'static [Choice],
        focus: SegmentControl,
    },
    List(ListControl),
    /// The element around the switch. The switch itself is the next one for the keyboard.
    Switch(FocusHandle),
    Number(NumberControl),
    Paths(PathsControl),
    Pairs(PairsControl),
}

impl Control {
    /// Returns whether the control of an earlier field also serves a new one.
    pub fn fits(&self, shown: &Field, field: &Field) -> bool {
        match (&shown.kind, &field.kind) {
            // The controls contain the choices and the range.
            (Kind::Choice { .. } | Kind::Number { .. }, _) => shown.kind == field.kind,
            (shown, field) => mem::discriminant(shown) == mem::discriminant(field),
        }
    }

    /// Focuses the field, and selects a part of its text. `choice` is the selected value.
    pub fn focus(
        &self,
        place: Option<Range<usize>>,
        choice: &str,
        window: &mut Window,
        cx: &mut App,
    ) {
        match self {
            Self::Text(control) => control.focus(place, window, cx),
            Self::Line(control) => control.focus(place, window, cx),
            Self::Segments { choices, focus } => {
                if let Some(focus) = position(choices, choice).and_then(|index| focus.get(index)) {
                    focus.focus(window, cx);
                }
            }
            Self::List(control) => control
                .state
                .update(cx, |state, cx| state.focus(window, cx)),
            Self::Switch(focus) => {
                focus.focus(window, cx);
                window.focus_next(cx);
            }
            Self::Number(control) => {
                control
                    .state
                    .update(cx, |state, cx| state.focus(window, cx));
            }
            Self::Paths(control) => control.focus(window, cx),
            Self::Pairs(control) => control.focus(window, cx),
        }
    }
}

impl Form {
    pub(crate) fn create(
        &mut self,
        field: &Field,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Control {
        match field.kind {
            Kind::Text { language } | Kind::Content { language } => {
                Control::Text(self.create_text(field, language, window, cx))
            }
            Kind::Line | Kind::Secret => Control::Line(self.create_line(field, window, cx)),
            Kind::Choice { choices, .. } if has_segments(choices) => Control::Segments {
                choices,
                focus: choices.iter().map(|_| cx.focus_handle()).collect(),
            },
            Kind::Choice { choices, .. } => {
                Control::List(self.create_list(field, choices, window, cx))
            }
            Kind::Switch { .. } => Control::Switch(cx.focus_handle()),
            Kind::Number {
                minimum, maximum, ..
            } => Control::Number(self.create_number(field, (minimum, maximum), window, cx)),
            Kind::Paths { .. } => Control::Paths(PathsControl::new(cx)),
            Kind::Pairs { names, values } => {
                Control::Pairs(self.create_pairs(field.id, [names, values], window, cx))
            }
        }
    }

    /// Adapts a control to a new description of its field and to a new value.
    pub(crate) fn renew(
        &mut self,
        control: &mut Control,
        shown: &Field,
        field: &Field,
        before: &Input,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match control {
            Control::Text(control) => self.renew_text(control, shown, field, before, window, cx),
            Control::Line(control) => self.renew_line(control, shown, field, before, window, cx),
            Control::List(control) => control.set(self.input.choice(field.id), window, cx),
            Control::Number(control) => self.renew_number(control, field, before, window, cx),
            Control::Pairs(control) => {
                if let Kind::Pairs { names, values } = field.kind {
                    self.renew_pairs(control, field, [names, values], before, window, cx);
                }
            }
            Control::Segments { .. } | Control::Switch(_) | Control::Paths(_) => {}
        }
    }
}
