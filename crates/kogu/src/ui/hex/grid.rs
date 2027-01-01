//! The rows with the bytes, the pointer, and the keys.

use std::ops::Range;

use gpui_kit::{
    AnyElement, App, Bounds, Context, ElementInputHandler, EntityInputHandler, HighlightStyle,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point, Role, ScrollEvent,
    SharedString, StatefulInteractiveElement as _, Styled as _, StyledText, UTF16Selection,
    UnderlineStyle, Window,
    base::{ElementExt as _, TestSupportExt as _, TestTextExt as _},
    canvas, combine_highlights,
    component::{
        ActiveTheme as _,
        input::{Copy, Cut, Paste, Redo, SelectAll, Undo},
        scroll::Scrollbar,
    },
    div, font, point,
    prelude::FluentBuilder as _,
    px, size, text,
};
use kogu_tool::{Problem, Tone};
use kogu_ui::theme::{BODY, tone_color};

use super::{
    HexView, Selection, Side,
    columns::{Columns, hidden_bytes},
};
use crate::actions::{BYTES_CONTEXT, NextSide, PreviousSide};

/// The height of a row at the original text size.
const ROW: Pixels = px(20.);
/// The space at the left and the right edge of a row. Eight bytes fit into the narrowest
/// window.
const PADDING: Pixels = px(12.);

/// The bytes of the visible rows from the last drawing.
#[derive(Default)]
pub(super) struct Visible {
    range: Range<u64>,
    revision: u64,
    bytes: Vec<u8>,
    pub problem: Option<Problem>,
}

fn row_height(cx: &App) -> Pixels {
    ROW * (cx.theme().font_size / px(16.))
}

/// Returns the bytes of a row that are in a range.
fn in_row(range: &Range<u64>, start: u64, count: usize) -> Option<Range<usize>> {
    let end = start + count as u64;
    let part = range.start.max(start)..range.end.min(end);
    // The numbers are smaller than a row.
    (!part.is_empty()).then(|| (part.start - start) as usize..(part.end - start) as usize)
}

impl HexView {
    /// Makes a position visible in the column of the position.
    pub(super) fn reveal(&self, position: u64) {
        let row = position / self.columns.bytes();
        let places = self.places(position, self.side);
        let start = if places.start == self.columns.places(0..1, Side::Hex).start {
            // The number of the row belongs to the first byte.
            px(0.)
        } else {
            self.left(places.start) - PADDING
        };
        self.scroll
            .reveal(row, start..self.left(places.end) + PADDING);
    }

    /// Returns the characters of a position in its row.
    fn places(&self, position: u64, side: Side) -> Range<usize> {
        let index = (position % self.columns.bytes()) as usize;
        self.columns.places(index..index + 1, side)
    }

    fn left(&self, place: usize) -> Pixels {
        PADDING + self.character * place as f32
    }

    /// Returns the area of a position in the view.
    fn area(&self, position: u64, side: Side, cx: &App) -> Bounds<Pixels> {
        let places = self.places(position, side);
        let origin = self.scroll.origin(position / self.columns.bytes());
        Bounds::new(
            origin + point(self.left(places.start), px(0.)),
            size(self.character * places.len() as f32, row_height(cx)),
        )
    }

    /// Reads the visible bytes, unless the last drawing already has them.
    fn read_visible(&mut self) {
        let bytes = self.columns.bytes();
        let rows = self.scroll.visible();
        let range = rows.start * bytes..(rows.end * bytes).min(self.length());
        if self.visible.revision == self.revision && self.visible.range == range {
            return;
        }
        let read = self.content().map(|content| content.read(range.clone()));
        let (bytes, problem) = match read {
            Some(Ok(bytes)) => (bytes, None),
            Some(Err(problem)) => (Vec::new(), Some(problem)),
            None => (Vec::new(), None),
        };
        self.visible = Visible {
            range,
            revision: self.revision,
            bytes,
            problem,
        };
    }

    /// Takes the size of the font and of the view.
    fn measure(&mut self, window: &Window, cx: &App) {
        let text = window.text_system();
        let id = text.resolve_font(&font(cx.theme().mono_font_family.clone()));
        let size_of_text = BODY.to_pixels(window.rem_size());
        self.character = text.ch_advance(id, size_of_text).unwrap_or(px(8.));
        let bounds = self.scroll.bounds();
        let width = ((bounds.size.width - PADDING * 2.) / self.character).max(0.) as usize;
        let columns = Columns::new(self.length(), width);
        let first = self.scroll.visible().start * self.columns.bytes();
        let has_new_rows = columns.bytes() != self.columns.bytes();
        self.columns = columns;
        self.scroll.measure(bounds, self.rows(), self.row_size(cx));
        if has_new_rows {
            self.scroll.show_from(first / columns.bytes());
        }
    }

    /// Returns the number of the rows. The last one has space for a new byte.
    fn rows(&self) -> u64 {
        self.length() / self.columns.bytes() + 1
    }

    fn row_size(&self, cx: &App) -> gpui_kit::Size<Pixels> {
        let width = self.left(self.columns.width()) + PADDING;
        size(width, row_height(cx))
    }

    fn hit(&self, position: Point<Pixels>) -> (Side, u64) {
        let (row, left) = self.scroll.hit(position);
        let (side, index) = self.columns.hit((left - PADDING) / self.character);
        let position = row * self.columns.bytes() + index as u64;
        (side, position.min(self.length()))
    }

    /// Moves the position, and also the start of the selection without `extends`.
    fn go(&mut self, head: u64, extends: bool, cx: &mut Context<Self>) {
        let last = self.length();
        // A selection contains only bytes.
        let head = if extends {
            head.min(last.saturating_sub(1))
        } else {
            head.min(last)
        };
        let anchor = if extends { self.selection.anchor } else { head };
        self.select(Selection { anchor, head }, cx);
    }

    fn press_pointer(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus.focus(window, cx);
        let (side, position) = self.hit(event.position);
        self.side = side;
        self.is_dragging = true;
        self.go(position, event.modifiers.shift, cx);
    }

    fn move_pointer(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if !event.dragging() {
            // The user released the button outside the window.
            self.is_dragging = false;
            return;
        }
        let (_, position) = self.hit(event.position);
        if self.is_dragging && self.selection.head != position {
            self.go(position, true, cx);
        }
    }

    fn press(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let modifiers = event.keystroke.modifiers;
        if modifiers.control || modifiers.alt || modifiers.function {
            return;
        }
        let key = event.keystroke.key.as_str();
        let (head, last) = (self.selection.head, self.length());
        let row = self.columns.bytes();
        let start = head - head % row;
        let page = self.scroll.page() * row;
        let target = match (key, modifiers.platform) {
            ("left", false) => head.saturating_sub(1),
            ("right", false) => head + 1,
            ("up", false) => head.checked_sub(row).unwrap_or(head),
            // The last row can be shorter than the present one.
            ("down", false) if start + row > last => head,
            ("down", false) => head + row,
            ("pageup", false) => head.checked_sub(page).unwrap_or(head % row),
            ("pagedown", false) => head + page,
            ("left", true) => start,
            ("right", true) => start + row - 1,
            ("home", false) | ("up", true) => 0,
            ("end", false) | ("down", true) => last,
            ("backspace", false) => {
                cx.stop_propagation();
                self.delete_backward(cx);
                return;
            }
            ("delete", false) => {
                cx.stop_propagation();
                self.delete_forward(cx);
                return;
            }
            ("escape", false) if self.selection.is_range() || self.typing.digit.is_some() => {
                cx.stop_propagation();
                self.select(Selection::at(head), cx);
                return;
            }
            _ => return,
        };
        cx.stop_propagation();
        self.go(target, modifiers.shift, cx);
    }

    /// Moves to the other column, or to the next control after the last column.
    fn change_side(&mut self, side: Side, cx: &mut Context<Self>) {
        if self.side == side {
            cx.propagate();
        } else {
            self.side = side;
            self.typing.digit = None;
            self.reveal(self.selection.head);
            cx.notify();
        }
    }

    fn render_row(&self, row: u64, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let start = row * self.columns.bytes();
        let first = (start - self.visible.range.start) as usize;
        let last = first + self.columns.bytes() as usize;
        let bytes = &self.visible.bytes;
        let bytes = &bytes[first.min(bytes.len())..last.min(bytes.len())];
        let text = self.columns.write(start, bytes);
        let both = |part: Range<usize>| {
            [Side::Hex, Side::Text].map(|side| (side, self.columns.part(&text, part.clone(), side)))
        };
        let quiet = HighlightStyle::color(theme.muted_foreground);
        let hidden = hidden_bytes(bytes).map(|part| self.columns.part(&text, part, Side::Text));
        let quiet = std::iter::once(self.columns.position())
            .chain(hidden)
            .map(|range| (range, quiet));

        let color = tone_color(Tone::Caution, cx);
        let changed = HighlightStyle {
            color: Some(color),
            underline: Some(UnderlineStyle {
                thickness: px(1.),
                color: Some(color),
                wavy: false,
            }),
            ..HighlightStyle::default()
        };
        let changes = self.file.as_ref().map_or(&[][..], |file| &file.changes);
        let next = changes.partition_point(|change| change.range.end <= start);
        let mut changes: Vec<_> = changes[next..]
            .iter()
            .take_while(|change| change.range.start < start + bytes.len() as u64)
            .filter_map(|change| in_row(&change.range, start, bytes.len()))
            .flat_map(both)
            .map(|(_, range)| (range, changed))
            .collect();
        changes.sort_by_key(|(range, _)| range.start);

        let selected = self
            .selection
            .is_range()
            .then(|| in_row(&self.selected(), start, bytes.len()))
            .flatten();
        let selected = selected.into_iter().flat_map(both).map(|(side, range)| {
            let color = if side == self.side {
                theme.selection
            } else {
                theme.selection.opacity(0.5)
            };
            let style = HighlightStyle {
                background_color: Some(color),
                ..HighlightStyle::default()
            };
            (range, style)
        });
        let highlights = combine_highlights(combine_highlights(quiet, changes), selected);
        let origin = self.scroll.origin(row);
        let has_head = self.selection.head / self.columns.bytes() == row;
        let text = SharedString::from(text.clone());
        div()
            .id(("hex-row", row))
            .test_support()
            .role(Role::ListItem)
            .aria_label(text.clone())
            .when(has_head, |this| this.aria_active_descendant())
            .absolute()
            .top(origin.y)
            .left(origin.x + PADDING)
            .h(row_height(cx))
            .line_height(row_height(cx))
            .whitespace_nowrap()
            .child(StyledText::new(text.clone()).with_highlights(highlights))
            .test_text(text)
            .into_any_element()
    }

    /// Shows the position in both columns, and the unfinished text of the user.
    fn render_position(&self, window: &Window, cx: &App) -> Vec<AnyElement> {
        let theme = cx.theme();
        let head = if self.typing.digit.is_some() {
            self.selected().start
        } else {
            self.selection.head
        };
        let is_focused = self.focus.is_focused(window);
        let mark = |side: Side| {
            let area = self.area(head, side, cx);
            let color = if side == self.side && is_focused {
                theme.foreground
            } else {
                theme.muted_foreground.opacity(0.6)
            };
            let digit = self.typing.digit.filter(|_| side == Side::Hex);
            div()
                .absolute()
                .left(area.left() - px(1.))
                .top(area.top() + px(1.))
                .w(area.size.width + px(2.))
                .h(area.size.height - px(2.))
                .border_1()
                .border_color(color)
                .children(digit.map(|digit| {
                    // The first digit covers the old byte until the second one arrives.
                    let text = format!("{digit:x}_");
                    let content = div()
                        .size_full()
                        .whitespace_nowrap()
                        .bg(theme.background)
                        .child(text!(text.clone()));
                    content.id("hex-digit").test_support().aria_label(text)
                }))
                .line_height(area.size.height - px(4.))
                .into_any_element()
        };
        let mut marks: Vec<_> = [Side::Hex, Side::Text].map(mark).into();
        if !self.typing.composed.is_empty() {
            let area = self.area(head, self.side, cx);
            let composed = div()
                .absolute()
                .left(area.left())
                .top(area.top())
                .h(area.size.height)
                .line_height(area.size.height)
                .bg(theme.background)
                .underline()
                .child(text!(self.typing.composed.clone()));
            marks.push(composed.into_any_element());
        }
        marks
    }

    /// Receives the text of the keys and of the input methods, and follows the pointer
    /// outside the grid while the user drags.
    fn render_input(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (view, focus) = (cx.entity(), self.focus.clone());
        let is_dragging = self.is_dragging;
        canvas(
            |_, _, _| {},
            move |bounds, (), window, cx| {
                window.handle_input(&focus, ElementInputHandler::new(bounds, view.clone()), cx);
                if !is_dragging {
                    return;
                }
                let moved = view.downgrade();
                let released = moved.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase.bubble() {
                        // The listener can outlive the view for one frame.
                        let _ = moved.update(cx, |this, cx| this.move_pointer(event, cx));
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase.bubble() {
                        let _ = released.update(cx, |this, cx| {
                            this.is_dragging = false;
                            cx.notify();
                        });
                    }
                });
            },
        )
        .absolute()
        .size_full()
    }

    /// Shows the bytes and their characters.
    ///
    /// No component edits bytes.
    pub(super) fn render_grid(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.measure(window, cx);
        self.read_visible();
        let ring = cx.theme().ring;
        let view = cx.weak_entity();
        // The view explains a failure in the place of the rows.
        let (rows, marks) = if self.visible.problem.is_some() {
            (Vec::new(), Vec::new())
        } else {
            let rows = self.scroll.visible();
            let rows = rows.map(|row| self.render_row(row, cx)).collect();
            (rows, self.render_position(window, cx))
        };
        div()
            .id("hex-grid")
            .test_support()
            .role(Role::List)
            .aria_label("Bytes")
            .key_context(BYTES_CONTEXT)
            .track_focus(&self.focus)
            .tab_index(0)
            .relative()
            .size_full()
            .overflow_hidden()
            .font_family(cx.theme().mono_font_family.clone())
            .text_size(BODY)
            .cursor_text()
            .border_1()
            .border_color(ring.opacity(0.))
            .focus_visible(move |style| style.border_color(ring))
            .on_key_down(cx.listener(Self::press))
            .on_action(cx.listener(|this, _: &NextSide, _, cx| this.change_side(Side::Text, cx)))
            .on_action(cx.listener(|this, _: &PreviousSide, _, cx| {
                this.change_side(Side::Hex, cx);
            }))
            .on_action(cx.listener(|this, _: &Undo, _, cx| this.undo(cx)))
            .on_action(cx.listener(|this, _: &Redo, _, cx| this.redo(cx)))
            .on_action(cx.listener(|this, _: &Copy, window, cx| this.copy(window, cx)))
            .on_action(cx.listener(|this, _: &Cut, window, cx| this.cut(window, cx)))
            .on_action(cx.listener(|this, _: &Paste, window, cx| this.paste(window, cx)))
            .on_action(cx.listener(|this, _: &SelectAll, _, cx| {
                let all = 0..this.length();
                this.mark(Selection::of(&all), cx);
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press_pointer))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                cx.stop_propagation();
                this.scroll.move_by(event.delta.pixel_delta(row_height(cx)));
                cx.notify();
            }))
            .on_prepaint(move |bounds, window, cx| {
                // The page can be closed.
                let _ = view.update(cx, |this, cx| {
                    if this.scroll.bounds() != bounds {
                        this.scroll.measure(bounds, this.rows(), this.row_size(cx));
                        // GPUI ignores a notification while it draws.
                        cx.on_next_frame(window, |_, _, cx| cx.notify());
                    }
                });
            })
            .child(self.render_input(cx))
            .children(rows)
            .children(marks)
            .child(Scrollbar::new(&self.scroll))
            .into_any_element()
    }
}

/// The editor is not a text for macOS, because the bytes have no UTF-16 positions. An
/// input method only needs the place of its window.
impl EntityInputHandler for HexView {
    fn text_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        None
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let end = self.typing.composed.encode_utf16().count();
        Some(UTF16Selection {
            range: end..end,
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let end = self.typing.composed.encode_utf16().count();
        (end > 0).then_some(0..end)
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let text = std::mem::take(&mut self.typing.composed);
        if !text.is_empty() {
            self.type_text(&text, cx);
        }
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.type_text(text, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        text.clone_into(&mut self.typing.composed);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        element: Bounds<Pixels>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let area = self.area(self.selection.head, self.side, cx);
        Some(Bounds::new(element.origin + area.origin, area.size))
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}
