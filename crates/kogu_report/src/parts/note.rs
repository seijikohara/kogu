//! A sentence about the result.

use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, Render, Role,
    StatefulInteractiveElement as _, Styled as _, Window,
    base::{TestSupportExt as _, TestTextExt as _},
    component::{ActiveTheme as _, Icon, Sizable as _, h_flex},
    div, relative,
};
use kogu_tool::{Note, Tone};
use kogu_ui::theme::{BODY, tone_color, tone_icon};

use crate::section::{Host, PartOf, Section};

/// The part of the color in the background. The text stays readable.
const TINT: f32 = 0.08;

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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let color = tone_color(self.note.tone, cx);
        let background = match self.note.tone {
            Tone::Plain => cx.theme().muted,
            _ => color.opacity(TINT),
        };
        h_flex()
            .id("note")
            .test_support()
            .role(Role::Note)
            .aria_label(self.note.text.clone())
            .items_start()
            .gap_2()
            .px_4()
            .py_2()
            .bg(background)
            .text_size(BODY)
            .line_height(relative(1.5))
            .children(tone_icon(self.note.tone).map(|icon| {
                // The box is as high as the first line, so the icon is in its middle.
                h_flex()
                    .flex_none()
                    .h(gpui_kit::rems(BODY.0 * 1.5))
                    .child(Icon::new(icon).small().text_color(color))
            }))
            .child(
                div()
                    .min_w_0()
                    .child(self.note.text.clone())
                    .test_text(self.note.text.clone()),
            )
    }
}
