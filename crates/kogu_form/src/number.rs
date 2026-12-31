//! The whole numbers.

use gpui_kit::{
    App, AppContext as _, Context, Entity, Subscription, Window,
    component::input::{InputEvent, InputState},
};
use kogu_tool::{Field, Input, Value};

use crate::{Form, control::Control};

pub(crate) struct NumberControl {
    pub state: Entity<InputState>,
    minimum: i64,
    maximum: i64,
    _subscription: Subscription,
}

impl NumberControl {
    /// Returns the number of characters in the longest number.
    pub fn digits(&self) -> usize {
        let length = |number: i64| number.to_string().len();
        length(self.minimum).max(length(self.maximum))
    }

    fn set(&self, number: i64, window: &mut Window, cx: &mut App) {
        let text = number.to_string();
        if self.state.read(cx).value() != text {
            self.state
                .update(cx, |state, cx| state.replace_all(text, window, cx));
        }
    }
}

/// Returns whether a text is a number, or the start of one.
fn is_start(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    digits.is_empty()
        || (digits.bytes().all(|byte| byte.is_ascii_digit()) && text.parse::<i64>().is_ok())
}

impl Form {
    pub(crate) fn create_number(
        &mut self,
        field: &Field,
        (minimum, maximum): (i64, i64),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> NumberControl {
        let id = field.id;
        let number = self.input.number(id);
        #[expect(
            clippy::cast_precision_loss,
            reason = "only the last digits of a huge limit change"
        )]
        let state = cx.new(|cx| {
            InputState::new(window, cx)
                .step(1.)
                .min(minimum as f64)
                .max(maximum as f64)
                .validate(|text, _| is_start(text))
                .default_value(number.to_string())
        });
        let subscription =
            cx.subscribe_in(&state, window, move |form, state, event, window, cx| {
                match event {
                    InputEvent::Change => {
                        // An empty text and a single minus sign keep the earlier number.
                        if let Ok(number) = state.read(cx).value().parse::<i64>() {
                            let number = number.clamp(minimum, maximum);
                            form.change(id, Value::Number(number), cx);
                        }
                    }
                    InputEvent::Blur => form.correct_numbers(window, cx),
                    _ => {}
                }
            });
        NumberControl {
            state,
            minimum,
            maximum,
            _subscription: subscription,
        }
    }

    pub(crate) fn renew_number(
        &self,
        control: &NumberControl,
        field: &Field,
        before: &Input,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let number = self.input.number(field.id);
        if before.number(field.id) != number {
            control.set(number, window, cx);
        }
    }

    /// Shows the numbers that the tool uses in place of unfinished texts.
    pub(crate) fn correct_numbers(&self, window: &mut Window, cx: &mut Context<Self>) {
        for (field, control) in self.fields.iter().zip(&self.controls) {
            if let Control::Number(control) = control {
                control.set(self.input.number(field.id), window, cx);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::is_start;

    #[test]
    fn a_number_has_only_digits_and_a_sign() {
        for text in ["", "-", "0", "-12", "007"] {
            assert!(is_start(text), "{text}");
        }
        for text in ["+1", "1.5", "--1", "1-", "a", "99999999999999999999"] {
            assert!(!is_start(text), "{text}");
        }
    }
}
