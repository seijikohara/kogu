//! The values and the editors of the fields.

use std::ops::Range;

use gpui_kit::{App, Context, EventEmitter, Window};
use kogu_tool::{Field, Input, Problem};

/// What the user did in the form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormEvent {
    /// A value changed.
    Changed,
    /// The user pressed ⌘↩, or Return in a field with one line.
    Submit,
}

/// The values of a tool, and the editors for them.
pub struct Form {
    fields: Vec<Field>,
    input: Input,
}

impl EventEmitter<FormEvent> for Form {}

impl Form {
    pub fn new(_window: &mut Window, _cx: &mut Context<Self>) -> Self {
        Self {
            fields: Vec::new(),
            input: Input::default(),
        }
    }

    /// Shows the fields with the values. A field that has the same identifier and the
    /// same type as before keeps its editor. The caret and the undo steps then stay,
    /// unless the value is a different one. The function sends no event.
    pub fn show(
        &mut self,
        fields: Vec<Field>,
        input: Input,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.fields = fields;
        self.input = input;
        cx.notify();
    }

    pub fn fields(&self) -> &[Field] {
        &self.fields
    }

    /// Returns the mode and the present values. The values of the fields that the form
    /// does not show stay in the input.
    pub fn input(&self, _cx: &App) -> Input {
        self.input.clone()
    }

    /// Shows a problem at its field. `None` removes the earlier problem.
    pub fn show_problem(
        &mut self,
        _problem: Option<&Problem>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.notify();
    }

    /// Returns whether the form has the field of a problem. The page shows all other
    /// problems.
    pub fn shows(&self, problem: &Problem) -> bool {
        let has_field = |id| self.fields.iter().any(|field| field.id == id);
        problem.field.is_some_and(has_field)
    }

    /// Focuses a field, and selects the bytes in its text.
    pub fn go_to(
        &mut self,
        _field: &str,
        _place: Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
    }

    /// Focuses the first field for a text.
    pub fn focus_first(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {}

    /// Sets whether the editors continue a long line in the next row.
    pub fn set_wrap(&mut self, _is_on: bool, _window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
    }
}
