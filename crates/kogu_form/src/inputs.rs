//! The texts, the files, and the rows with names and values.

use gpui_kit::{Context, Entity, IntoElement, Render, Window, div};

use crate::Form;

/// How the large fields share the space.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Arrangement {
    /// All fields are in one column.
    #[default]
    Column,
    /// The large fields are next to each other. The small fields are above.
    Row,
}

/// The fields below the options.
pub struct Inputs {
    form: Entity<Form>,
    arrangement: Arrangement,
}

impl Inputs {
    pub fn new(form: Entity<Form>, cx: &mut Context<Self>) -> Self {
        cx.observe(&form, |_, _, cx| cx.notify()).detach();
        Self {
            form,
            arrangement: Arrangement::default(),
        }
    }

    pub fn set_arrangement(&mut self, arrangement: Arrangement, cx: &mut Context<Self>) {
        if self.arrangement != arrangement {
            self.arrangement = arrangement;
            cx.notify();
        }
    }
}

impl Render for Inputs {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let _ = &self.form;
        div()
    }
}
