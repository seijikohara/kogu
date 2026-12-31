//! An editor that shows a text and does not accept changes.

use gpui_kit::{
    App, AppContext as _, Entity, Focusable as _, InteractiveElement as _, IntoElement, Pixels,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    base::{TestSupportExt as _, TestTextExt as _},
    canvas,
    component::{
        ActiveTheme as _,
        input::{Editor, EditorState, RopeExt as _},
    },
    px,
};
use kogu_tool::format;
use kogu_ui::{elements::caption, long_lines, theme::BODY};

use super::rows::scale;

/// A longer text has no colors, and its search runs in the background. The unit is bytes.
///
/// A longer text continues no line in the next row, unless the view cuts the text. The editor
/// measures the complete text before the first drawing of continued lines. The editor needs
/// about 0.3 s for each megabyte without optimization.
const LARGE_TEXT: usize = 1_000_000;
/// A longer line is a long line. The unit is bytes.
///
/// Without continued lines, the editor draws each visible line completely. A window full of
/// lines with 50 KB needs about 0.25 s for a drawing without optimization.
const LONG_LINE: usize = 50_000;
/// The view cuts a large text if its long lines together have more bytes.
const LONG_LINES: usize = 1_000_000;
/// The length of the visible part of a cut text in bytes. The lines of the part can continue
/// in the next row.
const SHOWN_LENGTH: usize = 1_000_000;
/// The height of the explanation above a cut text. A narrow view needs two rows.
const NOTE_HEIGHT: Pixels = px(48.);
/// The height of a line as a part of the text size. The editor uses the same value.
const LINE_HEIGHT: f32 = 1.5;
/// The padding of the editor and the horizontal scroll bar.
const EXTRA_HEIGHT: Pixels = px(24.);

/// The part of a text that the editor shows, and the place of its search.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    /// The end of the visible part, or `None` for a complete text.
    cut: Option<Cut>,
    needs_find: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cut {
    end: usize,
    /// The number of lines in the complete text.
    lines: usize,
}

impl Shown {
    /// Decides which part of a text the editor shows. The function reads the complete text.
    pub fn new(content: &str) -> Self {
        let long_lines = || {
            let lengths = content.lines().map(str::len);
            lengths.filter(|length| *length > LONG_LINE).sum::<usize>()
        };
        let is_cut = is_large(content) && long_lines() > LONG_LINES;
        let cut = is_cut.then(|| Cut {
            end: content.floor_char_boundary(SHOWN_LENGTH),
            lines: content.lines().count(),
        });
        Self {
            cut,
            needs_find: is_large(content) || long_lines::is_long(content),
        }
    }

    /// Returns whether the text needs [`Find`](super::find::Find). The search of the editor
    /// would block the window.
    pub fn needs_find(self) -> bool {
        self.needs_find
    }

    /// Returns whether the lines of a text can continue in the next row.
    fn can_wrap(self, content: &str) -> bool {
        !is_large(content) || self.cut.is_some()
    }

    /// Returns the end of the visible part. The end of a complete text has no limit.
    pub fn end(self) -> usize {
        self.cut.map_or(usize::MAX, |cut| cut.end)
    }

    /// Returns whether the selection of the user contains the complete visible part of a cut
    /// text. A copy then contains the complete text.
    pub fn is_all_selected(self, editor: &Entity<EditorState>, window: &Window, cx: &App) -> bool {
        self.cut.is_some_and(|cut| {
            let has_focus = editor.focus_handle(cx).is_focused(window);
            has_focus && editor.read(cx).selected_range() == (0..cut.end)
        })
    }

    /// Returns the height of the explanation.
    pub fn note_height(self, cx: &App) -> Pixels {
        match self.cut {
            Some(_) => NOTE_HEIGHT * scale(cx),
            None => px(0.),
        }
    }

    /// Explains that the view cuts the text.
    pub fn render_note(self, content: &str, cx: &App) -> Option<impl IntoElement + use<>> {
        self.cut.map(|_| {
            let [shown, all] =
                [SHOWN_LENGTH, content.len()].map(|length| format::bytes(length as u64));
            let note = format!(
                "Kogu shows the first {shown} of {all}. Copy and Save use the complete text."
            );
            caption(note.clone(), cx)
                .id("cut")
                .test_support()
                .role(Role::Note)
                .aria_label(note.clone())
                .flex_none()
                .px_4()
                .py_1p5()
                .border_b_1()
                .border_color(cx.theme().border)
                .test_text(note)
        })
    }
}

pub fn is_large(content: &str) -> bool {
    content.len() > LARGE_TEXT
}

/// Creates an editor. The language is an extension or `text`.
pub fn create(
    content: &str,
    shown: Shown,
    language: &'static str,
    is_wrapped: bool,
    window: &mut Window,
    cx: &mut App,
) -> Entity<EditorState> {
    let is_wrapped = is_wrapped && shown.can_wrap(content);
    cx.new(|cx| {
        EditorState::new(window, cx)
            .language(language)
            .line_number(true)
            .soft_wrap(is_wrapped)
            .searchable(!shown.needs_find)
            // The tab key moves the focus, because the user cannot change the text.
            .indent_with_tab(false)
            .active_line_only_when_focused(true)
            .placeholder("The text is empty")
            .default_value(content[..shown.end().min(content.len())].to_owned())
    })
}

/// Sets whether a long line continues in the next row.
pub fn set_wrap(
    editor: &Entity<EditorState>,
    content: &str,
    shown: Shown,
    is_on: bool,
    window: &mut Window,
    cx: &mut App,
) {
    if shown.can_wrap(content) {
        editor.update(cx, |editor, cx| editor.set_soft_wrap(is_on, window, cx));
    }
}

/// Opens the search of the editor. Some texts need [`Find`](super::find::Find).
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
pub fn info(content: &str, shown: Shown, editor: &Entity<EditorState>, cx: &App) -> SharedString {
    let lines = shown.cut.map(|cut| cut.lines).unwrap_or_else(|| {
        let has_open_line = !content.is_empty() && !content.ends_with('\n');
        let ends = editor.read(cx).text().lines_len().saturating_sub(1);
        ends + usize::from(has_open_line)
    });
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
