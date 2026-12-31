//! A choice of two or more values in a row.

use gpui_kit::{AnyElement, App, IntoElement as _, Window};
use kogu_ui::elements::choice;

/// Shows a choice. Each value has its identifier and its label.
pub(super) fn radios<T: Copy + PartialEq + 'static>(
    id: &'static str,
    name: &'static str,
    values: &'static [(&'static str, &'static str, T)],
    selected: T,
    select: impl Fn(&T, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let position = values.iter().position(|(_, _, value)| *value == selected);
    let labels = values
        .iter()
        .map(|(id, label, _)| ((*id).into(), (*label).into()));
    let select = move |index: &usize, window: &mut Window, cx: &mut App| {
        if let Some((_, _, value)) = values.get(*index) {
            select(value, window, cx);
        }
    };
    choice(name, id, labels, position, select).into_any_element()
}
