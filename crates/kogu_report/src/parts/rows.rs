//! Rows with equal heights. The window draws only the visible ones.

use std::borrow::Cow;

use gpui_kit::{
    App, Div, FocusHandle, InteractiveElement as _, ParentElement as _, Pixels, Stateful,
    Styled as _, UniformList, UniformListScrollHandle,
    component::{ActiveTheme as _, scroll::Scrollbar},
    div, px,
};

/// The text size of the heights and the widths in the sections.
pub const NORMAL_TEXT_SIZE: Pixels = px(16.);
pub const ROW_HEIGHT: Pixels = px(28.);
/// The part of a long value that a row shows. The text system shapes the complete text
/// otherwise.
const VISIBLE_CHARACTERS: usize = 200;

/// Returns the size of the text as a part of the normal size.
pub fn scale(cx: &App) -> f32 {
    cx.theme().font_size / NORMAL_TEXT_SIZE
}

/// Returns the visible part of a value in one line.
pub fn visible_text(text: &str) -> Cow<'_, str> {
    let is_control = |character: char| character.is_control();
    let end = text.char_indices().nth(VISIBLE_CHARACTERS);
    let start = &text[..end.map_or(text.len(), |(end, _)| end)];
    if start.contains(is_control) {
        Cow::Owned(start.replace(is_control, " "))
    } else {
        Cow::Borrowed(start)
    }
}

/// Returns the row that a key selects, or `None` for other keys and for an empty list.
pub fn target(key: &str, current: Option<usize>, count: usize, page: usize) -> Option<usize> {
    let last = count.checked_sub(1)?;
    let row = match (key, current) {
        ("home", _) => 0,
        ("end", _) => last,
        ("up" | "down" | "pageup" | "pagedown", None) => 0,
        ("up", Some(row)) => row.saturating_sub(1),
        ("down", Some(row)) => row + 1,
        ("pageup", Some(row)) => row.saturating_sub(page),
        ("pagedown", Some(row)) => row + page,
        _ => return None,
    };
    Some(row.min(last))
}

/// Returns the number of rows that the page keys skip.
pub fn page(scroll: &UniformListScrollHandle, row_height: Pixels) -> usize {
    let height = scroll.0.borrow().base_handle.bounds().size.height;
    ((height / row_height) as usize).saturating_sub(1).max(1)
}

/// Shows rows that accept the focus, with a scroll bar.
pub fn focusable_rows(
    id: &'static str,
    rows: UniformList,
    scroll: &UniformListScrollHandle,
    focus: &FocusHandle,
    cx: &App,
) -> Stateful<Div> {
    let theme = cx.theme();
    let ring = theme.ring;
    div()
        .id(id)
        .relative()
        .size_full()
        .track_focus(focus)
        .tab_index(0)
        .border_1()
        .border_color(ring.opacity(0.))
        .focus_visible(move |style| style.border_color(ring))
        .child(rows.size_full().track_scroll(scroll))
        .child(Scrollbar::vertical(scroll))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_selects_a_row_inside_the_list() {
        assert_eq!(target("down", None, 3, 2), Some(0));
        assert_eq!(target("down", Some(1), 3, 2), Some(2));
        assert_eq!(target("down", Some(2), 3, 2), Some(2));
        assert_eq!(target("up", Some(0), 3, 2), Some(0));
        assert_eq!(target("pagedown", Some(0), 9, 4), Some(4));
        assert_eq!(target("pageup", Some(3), 9, 4), Some(0));
        assert_eq!(target("end", Some(0), 9, 4), Some(8));
        assert_eq!(target("home", Some(8), 9, 4), Some(0));
        assert_eq!(target("x", Some(8), 9, 4), None);
        assert_eq!(target("down", None, 0, 4), None);
    }

    #[test]
    fn a_long_value_is_one_short_line() {
        assert_eq!(visible_text("a\nb"), "a b");
        assert_eq!(visible_text(&"あ".repeat(300)).chars().count(), 200);
    }
}
