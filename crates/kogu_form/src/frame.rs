//! The parts that several fields have in common.

use gpui_kit::{
    App, Div, ExternalPaths, InteractiveElement as _, ParentElement as _, Rems, Role, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _,
    base::{ObservedElement, TestSupportExt as _},
    component::{
        ActiveTheme as _, Sizable as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div, rems, text,
};
use kogu_ui::{elements::button_caption, theme::BODY};

use crate::form::part;

/// The lowest height of a large field with its title, about 140 points. An editor in it
/// still shows five lines.
const LARGE_FIELD: Rems = rems(8.75);
/// The height of the title of a large field. The buttons need more space than the text.
const HEADING: Rems = rems(1.5);
/// The opacity of the area that receives a dropped file.
const DROP_OPACITY: f32 = 0.12;

/// The outermost element of a field.
type Frame = ObservedElement<Stateful<Div>>;

/// Returns the frame of a field that uses the free height.
pub(crate) fn large_field(id: &'static str) -> Frame {
    v_flex()
        .id(part(id, "field"))
        .test_support()
        .group(part(id, "drop"))
        .relative()
        .flex_1()
        .min_w_0()
        .min_h(LARGE_FIELD)
        .gap_1()
}

/// Returns the frame of a field with a fixed height.
pub(crate) fn small_field(id: &'static str) -> Frame {
    v_flex()
        .id(part(id, "field"))
        .test_support()
        .flex_none()
        .min_w_0()
        .gap_1()
}

/// Shows the title of a large field. The caller adds the buttons.
pub(crate) fn heading(label: &'static str) -> Div {
    h_flex().flex_none().h(HEADING).gap_1().child(
        div()
            .id(label)
            .role(Role::Heading)
            .aria_label(label)
            .flex_none()
            .pr_1()
            .text_size(BODY)
            .font_semibold()
            .child(label),
    )
}

/// Shows the title of a small field.
pub(crate) fn title(label: &'static str) -> Div {
    div().text_size(BODY).font_semibold().child(text!(label))
}

/// Shows how much a field contains, at the right end of its title.
pub(crate) fn extent(id: &str, text: String, cx: &App) -> Div {
    let text = SharedString::from(text);
    div().flex_1().min_w_0().flex().justify_end().child(
        button_caption(text.clone(), cx)
            .id(part(id, "info"))
            .test_support()
            .role(Role::Label)
            .aria_label(text)
            .min_w_0()
            .truncate(),
    )
}

/// Returns a button in the title of a field.
pub(crate) fn command(id: SharedString, label: &'static str) -> Button {
    Button::new(id).ghost().xsmall().label(label)
}

/// Marks a field while the user drags a file over it.
pub(crate) fn drop_target(id: &str, cx: &App) -> Div {
    let color = cx.theme().primary;
    div()
        .absolute()
        .inset_0()
        .invisible()
        .rounded(cx.theme().radius)
        .border_2()
        .border_color(color)
        .bg(color.opacity(DROP_OPACITY))
        .group_drag_over::<ExternalPaths>(part(id, "drop"), |style| style.visible())
}
