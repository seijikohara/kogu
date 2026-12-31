//! The state of a field in the window.

use std::{mem, ops::Range};

use gpui_kit::{App, Context, Window};
use kogu_tool::{Field, Input, Kind};

use crate::{Form, line::LineControl, text::TextControl};

/// The state that a field keeps between two drawings.
pub(crate) enum Control {
    Text(TextControl),
    Line(LineControl),
    /// The value alone describes the field.
    Stateless,
}

impl Control {
    /// Returns whether the control of an earlier field also serves a new one.
    pub fn fits(&self, shown: &Field, field: &Field) -> bool {
        match (&shown.kind, &field.kind) {
            // The list contains the choices.
            (Kind::Choice { .. }, Kind::Choice { .. }) => shown.kind == field.kind,
            (shown, field) => mem::discriminant(shown) == mem::discriminant(field),
        }
    }

    /// Focuses the field, and selects a part of its text.
    pub fn focus(&self, place: Option<Range<usize>>, window: &mut Window, cx: &mut App) {
        match self {
            Self::Text(control) => control.focus(place, window, cx),
            Self::Line(control) => control.focus(place, window, cx),
            Self::Stateless => {}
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
            _ => Control::Stateless,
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
            Control::Stateless => {}
        }
    }
}
