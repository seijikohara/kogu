//! The choices, the switches, and the numbers in one row.

use gpui_kit::{Context, Entity, IntoElement, Render, Window, div};

use crate::Form;

/// The row above the inputs. It is empty for a tool without options.
pub struct Options {
    form: Entity<Form>,
}

impl Options {
    pub fn new(form: Entity<Form>, cx: &mut Context<Self>) -> Self {
        cx.observe(&form, |_, _, cx| cx.notify()).detach();
        Self { form }
    }
}

impl Render for Options {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let _ = &self.form;
        div()
    }
}
