//! The values and the editors of the fields.

use std::{collections::HashMap, mem, ops::Range, path::PathBuf};

use gpui_kit::{
    App, Context, EventEmitter, InteractiveElement, KeyDownEvent, SharedString, Window,
    component::input::Enter,
};
use kogu_tool::{Field, Input, Kind, Problem, Value};

use crate::{control::Control, files::Facts, problem::Mark};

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
    pub(crate) fields: Vec<Field>,
    pub(crate) input: Input,
    /// The state of each field, in the order of `fields`.
    pub(crate) controls: Vec<Control>,
    pub(crate) problem: Option<Mark>,
    /// What the disk contains at the chosen paths.
    pub(crate) facts: HashMap<PathBuf, Facts>,
    pub(crate) wraps: bool,
}

impl EventEmitter<FormEvent> for Form {}

impl Form {
    pub fn new(_window: &mut Window, _cx: &mut Context<Self>) -> Self {
        Self {
            fields: Vec::new(),
            input: Input::default(),
            controls: Vec::new(),
            problem: None,
            facts: HashMap::new(),
            wraps: true,
        }
    }

    /// Shows the fields with the values. A field that has the same identifier and the
    /// same type as before keeps its editor. The caret and the undo steps then stay,
    /// unless the value is a different one. The function sends no event.
    pub fn show(
        &mut self,
        fields: Vec<Field>,
        mut input: Input,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        input.complete(&fields);
        let before = mem::replace(&mut self.input, input);
        let mut earlier: Vec<_> = mem::replace(&mut self.fields, fields)
            .into_iter()
            .zip(mem::take(&mut self.controls))
            .collect();
        for index in 0..self.fields.len() {
            let field = self.fields[index].clone();
            let position = earlier
                .iter()
                .position(|(shown, control)| shown.id == field.id && control.fits(shown, &field));
            let control = if let Some(position) = position {
                let (shown, mut control) = earlier.swap_remove(position);
                self.renew(&mut control, &shown, &field, &before, window, cx);
                control
            } else {
                self.create(&field, window, cx)
            };
            self.controls.push(control);
        }
        self.check_place(&before, cx);
        self.inspect_new_paths(cx);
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

    /// Returns whether the form has the field of a problem. The page shows all other
    /// problems.
    pub fn shows(&self, problem: &Problem) -> bool {
        problem.field.is_some_and(|id| self.position(id).is_some())
    }

    /// Focuses a field, and selects the bytes in its text.
    pub fn go_to(
        &mut self,
        field: &str,
        place: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(index) = self.position(field) {
            if let Control::Text(control) = &self.controls[index]
                && self.has_file(field)
            {
                control.file_focus.focus(window, cx);
                return;
            }
            self.controls[index].focus(place, self.input.choice(field), window, cx);
        }
    }

    /// Focuses the first field for a text.
    pub fn focus_first(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_text = |field: &Field| {
            matches!(
                field.kind,
                Kind::Text { .. } | Kind::Content { .. } | Kind::Line | Kind::Secret
            )
        };
        if let Some(id) = self
            .fields
            .iter()
            .find(|field| is_text(field))
            .map(|field| field.id)
        {
            self.go_to(id, None, window, cx);
        }
    }

    /// Sets whether the editors continue a long line in the next row.
    pub fn set_wrap(&mut self, is_on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.wraps = is_on;
        for control in &self.controls {
            if let Control::Text(control) = control {
                control.set_wrap(is_on, window, cx);
            }
        }
        cx.notify();
    }

    pub(crate) fn position(&self, id: &str) -> Option<usize> {
        self.fields.iter().position(|field| field.id == id)
    }

    /// Stores a value that the user entered, and informs the page.
    pub(crate) fn change(&mut self, id: &'static str, value: Value, cx: &mut Context<Self>) {
        if self.input.value(id) == Some(&value) {
            return;
        }
        self.input.set(id, value);
        self.forget_place(id, cx);
        cx.emit(FormEvent::Changed);
        cx.notify();
    }

    pub(crate) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.correct_numbers(window, cx);
        cx.emit(FormEvent::Submit);
    }

    /// Lets ⌘↩ submit the form in all controls below an element.
    pub(crate) fn submits<E: InteractiveElement>(element: E, cx: &mut Context<Self>) -> E {
        // Most controls have no action for the key.
        element.capture_key_down(cx.listener(|form, event: &KeyDownEvent, window, cx| {
            let key = &event.keystroke;
            if key.key == "enter" && key.modifiers.platform {
                cx.stop_propagation();
                form.submit(window, cx);
            }
        }))
    }

    /// Lets Return submit the form in an editor with one line. An open list uses the key
    /// first.
    pub(crate) fn submits_on_return<E: InteractiveElement>(
        element: E,
        cx: &mut Context<Self>,
    ) -> E {
        element.on_action(cx.listener(|form, _: &Enter, window, cx| form.submit(window, cx)))
    }
}

/// Returns the identifier of an element that belongs to a field.
pub(crate) fn part(field: &str, name: &str) -> SharedString {
    format!("{field}-{name}").into()
}
