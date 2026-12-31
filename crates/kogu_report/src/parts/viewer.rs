//! An editor that shows a text and does not accept changes.

use gpui_kit::{
    App, AppContext as _, Entity, IntoElement, Pixels, SharedString, Styled as _, Window, canvas,
    component::input::{Editor, EditorState, RopeExt as _},
    px,
};
use kogu_tool::format;
use kogu_ui::theme::BODY;

/// A longer text has no colors, and its search runs in the background. The unit is bytes.
const LARGE_TEXT: usize = 1_000_000;
/// A large text with a longer line continues in the next row. The unit is bytes.
const LONG_LINE: usize = 100_000;
/// The height of a line as a part of the text size. The editor uses the same value.
const LINE_HEIGHT: f32 = 1.5;
/// The padding of the editor and the horizontal scroll bar.
const EXTRA_HEIGHT: Pixels = px(24.);

pub fn is_large(content: &str) -> bool {
    content.len() > LARGE_TEXT
}

/// Reports if the lines of a text can continue in the next row.
///
/// The editor measures the complete text before the first drawing of continued lines. A large
/// text thus continues only for a long line, because the editor draws each line completely.
pub fn can_wrap(content: &str) -> bool {
    !is_large(content) || content.lines().any(|line| line.len() > LONG_LINE)
}

/// Creates an editor. The language is an extension or `text`.
pub fn create(
    content: &str,
    language: &'static str,
    is_wrapped: bool,
    window: &mut Window,
    cx: &mut App,
) -> Entity<EditorState> {
    let is_wrapped = is_wrapped && can_wrap(content);
    cx.new(|cx| {
        EditorState::new(window, cx)
            .language(language)
            .line_number(true)
            .soft_wrap(is_wrapped)
            .searchable(!is_large(content))
            // The tab key moves the focus, because the user cannot change the text.
            .indent_with_tab(false)
            .active_line_only_when_focused(true)
            .placeholder("The text is empty")
            .default_value(content.to_owned())
    })
}

/// Sets whether a long line continues in the next row.
pub fn set_wrap(
    editor: &Entity<EditorState>,
    content: &str,
    is_on: bool,
    window: &mut Window,
    cx: &mut App,
) {
    if can_wrap(content) {
        editor.update(cx, |editor, cx| editor.set_soft_wrap(is_on, window, cx));
    }
}

/// Opens the search of the editor. A large text needs [`Find`](super::find::Find).
pub fn find(editor: &Entity<EditorState>, window: &mut Window, cx: &mut App) {
    editor.update(cx, |editor, cx| {
        editor.focus(window, cx);
        editor.open_search(false, cx);
    });
}

pub fn render(editor: &Entity<EditorState>, title: &str) -> Editor {
    let label = if title.is_empty() { "Text" } else { title };
    Editor::new(editor)
        .readonly(true)
        .appearance(false)
        .bordered(false)
        .h_full()
        .text_size(BODY)
        .aria_label(label.to_owned())
}

/// Returns the number of lines before the first drawing.
pub fn lines(editor: &Entity<EditorState>, cx: &App) -> usize {
    editor.read(cx).text().lines_len().max(1)
}

/// Returns the size and the number of lines, such as `13 bytes, 3 lines`.
pub fn info(content: &str, editor: &Entity<EditorState>, cx: &App) -> SharedString {
    let has_open_line = !content.is_empty() && !content.ends_with('\n');
    let ends = editor.read(cx).text().lines_len().saturating_sub(1);
    let lines = ends + usize::from(has_open_line);
    let size = format::bytes(content.len() as u64);
    format!("{size}, {}", format::count(lines, "line")).into()
}

/// Returns the height of an editor with a number of rows.
pub fn height(rows: usize, window: &Window) -> Pixels {
    let line_height = BODY.to_pixels(window.rem_size()) * LINE_HEIGHT;
    line_height.ceil() * rows as f32 + EXTRA_HEIGHT
}

/// Reports a new number of rows. The number is known only after the layout of the editor.
pub fn follow_rows(
    editor: &Entity<EditorState>,
    rows: usize,
    report: impl FnOnce(usize, &mut App) + 'static,
) -> impl IntoElement {
    let editor = editor.clone();
    canvas(
        move |_, _, cx| {
            let count = editor.read(cx).display_map().wrap_row_count().max(1);
            if count != rows {
                // A change during the drawing would not draw the window again.
                cx.defer(move |cx| report(count, cx));
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_0()
}
