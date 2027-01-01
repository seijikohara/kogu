//! The problem of a value, below its field.

use std::ops::Range;

use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    SharedString, Styled as _, Window,
    base::TestSupportExt as _,
    component::{
        ActiveTheme as _, Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div, text,
};
use kogu_tool::{Field, Input, Problem, Tone, place};
use kogu_ui::{
    assets::IconName,
    elements::caption,
    theme::{BODY, tone_color},
};

use crate::{Form, control::Control, form::part};

/// A problem that the form shows at a field.
pub(crate) struct Mark {
    field: &'static str,
    message: SharedString,
    hint: SharedString,
    /// The wrong bytes, until the text changes.
    place: Option<Place>,
}

struct Place {
    bytes: Range<usize>,
    /// The line and the column, such as `Line 2, column 5`.
    label: SharedString,
}

impl Place {
    fn new(text: &str, bytes: Range<usize>) -> Self {
        let (line, column) = place::line_and_column(text, bytes.start);
        let label = if text.contains('\n') {
            format!("Line {line}, column {column}")
        } else {
            format!("Column {column}")
        };
        Self {
            bytes,
            label: label.into(),
        }
    }
}

impl Form {
    /// Shows a problem at its field. `None` removes the earlier problem.
    pub fn show_problem(
        &mut self,
        problem: Option<&Problem>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(earlier) = self.problem.take() {
            self.underline(earlier.field, None, cx);
        }
        let shown = problem.filter(|problem| !problem.is_canceled());
        self.problem = shown.and_then(|problem| {
            let field = problem.field?;
            let text = self.input.text(field);
            // A problem in a file has no place in the window.
            let bytes = problem.place.clone().filter(|_| !self.has_file(field));
            Some(Mark {
                field,
                message: problem.message.clone().into(),
                hint: problem.hint.clone().into(),
                place: bytes.map(|bytes| Place::new(text, bytes)),
            })
        });
        if let Some(mark) = &self.problem
            && let Some(place) = &mark.place
        {
            let line = visible(self.input.text(mark.field), &place.bytes);
            self.underline(mark.field, Some((line, &mark.message)), cx);
        }
        cx.notify();
    }

    fn underline(&self, field: &str, wrong: Option<(Range<usize>, &str)>, cx: &mut Context<Self>) {
        if let Some(index) = self.position(field)
            && let Control::Text(control) = &self.controls[index]
        {
            control.underline(wrong, cx);
        }
    }

    /// Removes the place of a problem after the text of its field changed. The message
    /// stays until the next result.
    pub(crate) fn forget_place(&mut self, field: &str, cx: &mut Context<Self>) {
        if let Some(mark) = &mut self.problem
            && mark.field == field
            && mark.place.take().is_some()
        {
            self.underline(field, None, cx);
        }
    }

    /// Removes the place of a problem if the page replaced the text.
    pub(crate) fn check_place(&mut self, before: &Input, cx: &mut Context<Self>) {
        if let Some(field) = self.problem.as_ref().map(|mark| mark.field)
            && before.value(field) != self.input.value(field)
        {
            self.forget_place(field, cx);
        }
    }

    /// Shows the explanation and the problem of a field.
    pub(crate) fn render_notes(&self, field: &Field, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut notes = Vec::new();
        if !field.help.is_empty() {
            notes.push(caption(field.help, cx).flex_none().into_any_element());
        }
        notes.extend(self.render_problem(field.id, cx));
        notes
    }

    /// Shows the problem of a field.
    ///
    /// The component `Alert` accepts only a text, and the message here has a link to its place.
    pub(crate) fn render_problem(&self, id: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let mark = self.problem.as_ref().filter(|mark| mark.field == id)?;
        let color = tone_color(Tone::Bad, cx);
        let place = mark.place.as_ref().map(|place| {
            let (field, bytes) = (mark.field, place.bytes.clone());
            Button::new(part(id, "place"))
                .link()
                .small()
                .label(place.label.clone())
                .on_click(cx.listener(move |form, _, window, cx| {
                    form.go_to(field, Some(bytes.clone()), window, cx);
                }))
        });
        let has_hint = !mark.hint.is_empty();
        let row = h_flex()
            .id(part(id, "problem"))
            .test_support()
            .flex_none()
            .items_start()
            .gap_1p5()
            .text_size(BODY)
            .child(
                Icon::new(IconName::CircleX)
                    .small()
                    .flex_none()
                    .mt_0p5()
                    .text_color(color),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap_x_2()
                            .child(div().min_w_0().child(text!(mark.message.clone())))
                            .children(place),
                    )
                    .children(has_hint.then(|| {
                        div()
                            .text_color(cx.theme().muted_foreground)
                            .child(text!(mark.hint.clone()))
                    })),
            );
        Some(row.into_any_element())
    }
}

/// Returns the bytes for the line below a wrong part. An empty part, for example at the end
/// of the text, has no width, so the line is below the nearest character.
fn visible(text: &str, bytes: &Range<usize>) -> Range<usize> {
    let start = place::character(text, bytes.start).start;
    let end = place::character(text, bytes.end).start;
    if start < end {
        return start..end;
    }
    let next = place::character(text, start);
    if !next.is_empty() && !text[next.clone()].starts_with('\n') {
        next
    } else {
        place::character(text, start.saturating_sub(1)).start..start
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_place_gets_a_visible_line() {
        assert_eq!(visible("abc", &(1..2)), 1..2);
        assert_eq!(visible("abc", &(1..1)), 1..2);
        assert_eq!(visible("abc", &(3..3)), 2..3);
        assert_eq!(visible("あ\nb", &(3..3)), 0..3);
        assert_eq!(visible("", &(0..0)), 0..0);
        // The place is outside the text.
        assert_eq!(visible("ab", &(9..12)), 1..2);
    }

    #[test]
    fn a_short_text_needs_no_line_number() {
        assert_eq!(Place::new("a+(", 2..3).label, "Column 3");
        assert_eq!(Place::new("a\nあb", 5..6).label, "Line 2, column 2");
    }
}
