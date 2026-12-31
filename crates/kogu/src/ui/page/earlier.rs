//! The mark of a result that belongs to earlier values.

use gpui_kit::{App, Context, Window};
use kogu_tool::{Input, Trigger};
use kogu_ui::notices;

use super::{Outcome, Page};

impl Page {
    /// Returns whether the result belongs to other values than the present ones, and only
    /// a click replaces it.
    pub fn is_outdated(&self) -> bool {
        self.is_outdated
    }

    /// Returns the values that led to the outcome.
    fn result_input(&self) -> Option<&Input> {
        match &self.outcome {
            Outcome::Report(input) => Some(input),
            Outcome::Problem(_) => self.failed.as_ref(),
            Outcome::Nothing | Outcome::Stopped => None,
        }
    }

    /// Returns the input that belongs to the values on the page. It differs from the present
    /// one while the page shows an earlier result.
    pub fn shown_input(&self, cx: &App) -> Input {
        let present = self.input(cx);
        let earlier = self.result_input();
        let earlier = earlier.filter(|earlier| !self.has_values_of(earlier, &present, cx));
        earlier.cloned().unwrap_or(present)
    }

    /// Compares the values of the outcome with the present ones. A tool that runs without a
    /// click replaces its result soon, so the result needs no mark.
    pub(super) fn compare(&mut self, input: &Input, cx: &App) {
        self.is_outdated = !self.state.runs_alone()
            && self
                .result_input()
                .is_some_and(|earlier| !self.has_values_of(earlier, input, cx));
    }

    /// Returns whether the present input has the values of an earlier one. A field can
    /// disappear with its value, so the fields of both inputs count.
    pub(super) fn has_values_of(&self, earlier: &Input, present: &Input, cx: &App) -> bool {
        let fields = self.tool.fields(earlier);
        let visible = fields.iter().chain(self.form.read(cx).fields());
        are_equal(earlier, present, visible.map(|field| field.id))
    }

    /// Returns the name of the button that runs the tool.
    pub(super) fn run_label(&self) -> Option<&'static str> {
        match self.state.trigger {
            Trigger::Request { label } | Trigger::Again { label } => Some(label),
            _ => None,
        }
    }

    /// Shows the problem of the outcome at its field only for the values of the outcome.
    /// `has_forgotten` removes the mark of an outcome that disappeared.
    pub(super) fn mark_field(
        &self,
        has_forgotten: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let problem = match &self.outcome {
            Outcome::Problem(_) if self.is_outdated => None,
            Outcome::Problem(problem) => self.placed(problem, cx),
            // The field can explain that its value is missing.
            _ if !has_forgotten => return,
            _ => None,
        };
        self.form.update(cx, |form, cx| {
            form.show_problem(problem.as_ref(), window, cx);
        });
    }

    /// Explains why the files of an earlier result stay.
    pub(super) fn refuse_removal(&self, window: &mut Window, cx: &mut Context<Self>) {
        let label = self.run_label().unwrap_or("Run");
        let message = format!("Select “{label}”, and then select the files again.");
        let title = "The list belongs to earlier values";
        notices::inform(title, message, window, cx);
    }
}

/// Returns whether two inputs have the same mode and the same values in the visible
/// fields. The other values have no effect on the tool.
fn are_equal(
    earlier: &Input,
    present: &Input,
    mut fields: impl Iterator<Item = &'static str>,
) -> bool {
    earlier.mode() == present.mode()
        && fields.all(|id| {
            earlier.value(id) == present.value(id) || (earlier.is_empty(id) && present.is_empty(id))
        })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn only_the_visible_values_count() {
        let input = Input::new("a").with("name", "example.com");
        let equal = |other: &Input| are_equal(&input, other, ["name", "files"].into_iter());
        assert!(equal(&input.clone().with("hidden", 3)));
        assert!(equal(&input.clone().with("files", Vec::<PathBuf>::new())));
        assert!(!equal(&input.clone().with("name", "example.org")));
        assert!(!equal(
            &input.clone().with("files", vec![PathBuf::from("/a")])
        ));
        assert!(!equal(&Input::new("b").with("name", "example.com")));
    }
}
