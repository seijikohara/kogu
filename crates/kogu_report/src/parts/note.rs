//! A sentence about the result.

use gpui_kit::{Context, IntoElement, Render, Window};
use kogu_tool::Note;
use kogu_ui::elements::strip;

use crate::section::{Host, PartOf, Section};

pub struct NoteSection {
    note: PartOf<Note>,
}

impl Section for NoteSection {
    type Content = Note;

    fn new(note: PartOf<Note>, _: Host, _: &mut Window, _: &mut Context<Self>) -> Self {
        Self { note }
    }

    fn update(&mut self, note: PartOf<Note>, _: &mut Window, cx: &mut Context<Self>) {
        self.note = note;
        cx.notify();
    }
}

impl Render for NoteSection {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        strip("note", self.note.tone, self.note.text.clone())
    }
}
