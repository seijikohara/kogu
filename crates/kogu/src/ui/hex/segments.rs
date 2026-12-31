//! A choice of two or more values in a row, in the look of the forms.

use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window,
    base::{Radio, RadioGroup},
    component::{ActiveTheme as _, StyledExt as _},
    div,
    prelude::FluentBuilder as _,
    px,
};
use kogu_ui::theme::BODY;

/// Shows a choice. Each value has its identifier and its label.
pub(super) fn segments<T: Copy + PartialEq + 'static>(
    id: &'static str,
    name: &'static str,
    values: &[(&'static str, &'static str, T)],
    selected: T,
    select: impl Fn(&T, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let select = Rc::new(select);
    let theme = cx.theme();
    let (border, mark, surface, hover, ring) = (
        theme.border,
        theme.primary,
        theme.secondary,
        theme.secondary_hover,
        theme.ring,
    );
    let segments = values
        .iter()
        .enumerate()
        .map(|(index, (id, label, value))| {
            let (value, select) = (*value, select.clone());
            let is_selected = value == selected;
            Radio::new(*id)
                .checked(is_selected)
                .set_position(index + 1, values.len())
                .accessibility_label(*label)
                .on_change(move |_, _, window, cx| select(&value, window, cx))
                .relative()
                .flex()
                .items_center()
                .h_full()
                .px_2()
                .border_1()
                .border_color(gpui_kit::transparent_black())
                .focus_visible(move |style| style.border_color(ring))
                .when(index > 0, |this| this.border_l_1().border_color(border))
                .map(|this| {
                    if is_selected {
                        this.bg(surface).font_semibold()
                    } else {
                        this.hover(move |style| style.bg(hover))
                    }
                })
                .child(*label)
                .children(is_selected.then(|| {
                    // The line marks the selection like a tab.
                    div()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .h(px(2.))
                        .bg(mark)
                }))
        });
    RadioGroup::new(id)
        .aria_label(name)
        .flex()
        .flex_none()
        .h_6()
        .text_size(BODY)
        .border_1()
        .border_color(theme.input)
        .rounded(theme.radius)
        .overflow_hidden()
        .children(segments)
        .into_any_element()
}
