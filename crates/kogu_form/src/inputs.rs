//! The texts, the files, and the rows with names and values.

use gpui_kit::{
    AnyElement, App, Context, DragMoveEvent, Entity, ExternalPaths, InteractiveElement as _,
    IntoElement, ParentElement as _, PlatformInput, Render, ScrollHandle,
    StatefulInteractiveElement as _, Styled as _, Window,
    component::{h_flex, v_flex},
    div,
};
use kogu_tool::{Field, Kind};

use crate::{Form, control::Control};

/// The key context of the fields below the options.
pub const INPUTS_CONTEXT: &str = "KoguInputs";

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
    scroll: ScrollHandle,
}

impl Inputs {
    pub fn new(form: Entity<Form>, cx: &mut Context<Self>) -> Self {
        cx.observe(&form, |_, _, cx| cx.notify()).detach();
        Self {
            form,
            arrangement: Arrangement::default(),
            scroll: ScrollHandle::new(),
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let arrangement = self.arrangement;
        let content = self
            .form
            .update(cx, |form, cx| form.render_inputs(arrangement, cx));
        div()
            .id("inputs")
            .key_context(INPUTS_CONTEXT)
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .on_drag_move(notice_drag)
            .child(content)
    }
}

/// Lets the fields receive files after the user typed. The window ignores the position of
/// the mouse after a key, and a drag from the Finder does not end that state. A movement
/// of the mouse does.
fn notice_drag(event: &DragMoveEvent<ExternalPaths>, window: &mut Window, cx: &mut App) {
    if window.last_input_was_keyboard() {
        let movement = PlatformInput::MouseMove(event.event.clone());
        window.defer(cx, move |window, cx| {
            window.dispatch_event(movement, cx);
        });
    }
}

/// Returns whether a field uses the free height.
fn is_large(field: &Field) -> bool {
    matches!(
        field.kind,
        Kind::Text { .. } | Kind::Content { .. } | Kind::Paths { .. }
    )
}

impl Form {
    fn render_inputs(&self, arrangement: Arrangement, cx: &mut Context<Self>) -> AnyElement {
        let mut small = Vec::new();
        let mut large = Vec::new();
        for (field, control) in self.fields.iter().zip(&self.controls) {
            let Some(content) = self.render_input(field, control, cx) else {
                continue;
            };
            if arrangement == Arrangement::Row && is_large(field) {
                large.push(content);
            } else {
                small.push(content);
            }
        }
        let has_row = !large.is_empty();
        let column = v_flex()
            // The fields use the height of the window, and scroll if they need more.
            .min_h_full()
            .gap_4()
            .px_4()
            // The title of the first large field is level with the title of a result.
            .pt_2()
            .pb_3()
            .children(small)
            .children(has_row.then(|| h_flex().flex_1().items_stretch().gap_4().children(large)));
        Self::submits(column, cx).into_any_element()
    }

    fn render_input(
        &self,
        field: &Field,
        control: &Control,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        match (control, &field.kind) {
            (Control::Text(control), _) => Some(self.render_text(field, control, cx)),
            (Control::Line(control), _) => Some(self.render_line(field, control, cx)),
            (Control::Paths(control), Kind::Paths { wants, or_picture }) => {
                Some(self.render_paths(field, (*wants, *or_picture), control, cx))
            }
            (Control::Pairs(control), _) => Some(self.render_pairs(field, control, cx)),
            _ => None,
        }
    }
}
