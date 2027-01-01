//! Bytes with their positions and their characters.

mod line;

use std::ops::Range;

use gpui_kit::{
    AnyElement, App, Context, Font, HighlightStyle, InteractiveElement as _, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _,
    Pixels, Point, Rems, Render, Role, ScrollStrategy, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledText, UniformListScrollHandle, Window,
    base::{TestSupportExt as _, TestTextExt as _},
    canvas,
    component::{
        ActiveTheme as _,
        input::{Copy, SelectAll},
    },
    div, font,
    prelude::FluentBuilder as _,
    px, rems, text, uniform_list,
};
use kogu_tool::{Bytes, format};
use kogu_ui::theme::BODY;

use self::line::{Line, ROW, Side, hidden_bytes, write_hex};
use super::{
    rows::{focusable_rows, page, scale, target},
    text_width,
};
use crate::{
    actions::{copy_text, create_text, save, text_button, use_button},
    section::{Content as _, Header, Host, PartOf, Section},
    view::text_name,
};

const LINE_HEIGHT: Pixels = px(20.);
/// The space at the left and the right edge of a row.
const PADDING: Rems = rems(1.);
/// The space above and below the rows, and the lines that show the focus.
const EXTRA_HEIGHT: Pixels = px(10.);
const FILE_NAME: &str = "bytes.bin";
/// The number of characters for the measurement of the width.
const SAMPLE: usize = 64;

/// The bytes between the first and the last selected byte.
#[derive(Clone, Copy)]
struct Selection {
    /// The byte where the selection started.
    anchor: usize,
    /// The byte that the user moves.
    head: usize,
    /// The column that the user selected in. A copy has the format of the column.
    side: Side,
}

impl Selection {
    fn range(self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head) + 1
    }
}

/// Shows the bytes in rows.
///
/// No component shows bytes, or selects a range of them with the pointer and the keys.
pub struct BytesSection {
    bytes: PartOf<Bytes>,
    host: Host,
    line: Line,
    selection: Option<Selection>,
    is_dragging: bool,
    /// The width of a character, from the last drawing.
    character: Pixels,
    scroll: UniformListScrollHandle,
    focus: gpui_kit::FocusHandle,
}

impl Section for BytesSection {
    type Content = Bytes;
    const IS_LARGE: bool = true;

    fn new(bytes: PartOf<Bytes>, host: Host, _: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            line: line(&bytes),
            bytes,
            host,
            selection: None,
            is_dragging: false,
            character: px(1.),
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
        }
    }

    fn update(&mut self, bytes: PartOf<Bytes>, _: &mut Window, cx: &mut Context<Self>) {
        self.line = line(&bytes);
        self.bytes = bytes;
        let count = self.bytes.content.len();
        self.selection = self.selection.filter(|old| old.range().end <= count);
        cx.notify();
    }

    fn header(&self, _: &mut Window, cx: &mut Context<Self>) -> Header {
        let name = text_name(&self.bytes.title);
        let copy_hex = text_button("copy-hex", "Copy hex", format!("Copy hex of {name}"));
        let copy_hex = copy_hex.on_click(cx.listener(|this, _, window, cx| {
            this.copy(Side::Hex, window, cx);
        }));
        let copy_text = text_button("copy-text", "Copy text", format!("Copy text of {name}"));
        let copy_text = copy_text.on_click(cx.listener(|this, _, window, cx| {
            this.copy(Side::Text, window, cx);
        }));
        let save =
            crate::actions::save_button(name).on_click(cx.listener(|this, _, window, cx| {
                let content = this.bytes.content.clone();
                save(FILE_NAME, false, move || content, window, cx);
            }));
        let use_bytes = use_button(name).on_click(cx.listener(|this, _, window, cx| {
            let host = this.host.clone();
            this.create(Side::Hex, window, cx, move |text, _, cx| {
                host.use_text(text, false, cx);
            });
        }));
        let size = format::bytes(self.bytes.content.len() as u64);
        let info = match self.selection {
            Some(selection) => {
                let count = format::count(selection.range().len(), "byte");
                let position = self.bytes.start + selection.range().start as u64;
                format!("{size}, {count} selected at 0x{position:x}")
            }
            None => size,
        };
        Header {
            title: self.bytes.title(),
            info: info.into(),
            actions: [copy_hex, copy_text, save, use_bytes]
                .map(IntoElement::into_any_element)
                .into(),
        }
    }

    fn content_height(&self, _: &Window, cx: &App) -> Pixels {
        LINE_HEIGHT * scale(cx) * self.rows().max(1) as f32 + EXTRA_HEIGHT
    }
}

fn line(bytes: &Bytes) -> Line {
    let last = bytes.content.len().saturating_sub(1) as u64;
    Line::new(bytes.start.saturating_add(last))
}

impl BytesSection {
    fn rows(&self) -> usize {
        self.bytes.content.len().div_ceil(ROW)
    }

    /// Writes the selected bytes, or all bytes, in the background.
    fn create(
        &self,
        side: Side,
        window: &mut Window,
        cx: &mut App,
        then: impl FnOnce(String, &mut Window, &mut App) + 'static,
    ) {
        let content = self.bytes.content.clone();
        let range = self.selection.map_or(0..content.len(), Selection::range);
        let write = move || {
            let bytes = &content[range];
            match side {
                Side::Hex => write_hex(bytes),
                Side::Text => String::from_utf8_lossy(bytes).into_owned(),
            }
        };
        create_text(write, window, cx, then);
    }

    fn copy(&self, side: Side, window: &mut Window, cx: &mut App) {
        let format = match side {
            Side::Hex => "as numbers",
            Side::Text => "as text",
        };
        let name = match self.selection {
            Some(selection) => format::count(selection.range().len(), "byte"),
            None => text_name(&self.bytes.title).to_owned(),
        };
        self.create(side, window, cx, move |text, window, cx| {
            copy_text(&text, &format!("{name} {format}"), false, window, cx);
        });
    }

    fn copy_selection(&mut self, _: &Copy, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(selection) = self.selection {
            self.copy(selection.side, window, cx);
        }
    }

    fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(head) = self.bytes.content.len().checked_sub(1) {
            let side = self.selection.map_or(Side::Hex, |selection| selection.side);
            self.selection = Some(Selection {
                anchor: 0,
                head,
                side,
            });
            cx.notify();
        }
    }

    /// Moves the end of the selection, and also the start without `extends`.
    fn select(&mut self, head: usize, side: Side, extends: bool, cx: &mut Context<Self>) {
        let old = self.selection.filter(|_| extends);
        self.selection = Some(Selection {
            anchor: old.map_or(head, |old| old.anchor),
            head,
            side: old.map_or(side, |old| old.side),
        });
        self.scroll
            .scroll_to_item(head / ROW, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn press(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        if modifiers.platform {
            match key {
                "a" => self.select_all(&SelectAll, window, cx),
                "c" => self.copy_selection(&Copy, window, cx),
                _ => return,
            }
            cx.stop_propagation();
            return;
        }
        if modifiers.control || modifiers.alt || modifiers.function {
            return;
        }
        if key == "escape" {
            // The key closes a dialog if there is no selection.
            if self.selection.take().is_some() {
                cx.stop_propagation();
                cx.notify();
            }
            return;
        }
        let count = self.bytes.content.len();
        let current = self.selection.map(|selection| selection.head);
        // The keys move in the bytes instead of the rows.
        let (key, step) = match key {
            "left" => ("pageup", 1),
            "right" => ("pagedown", 1),
            "up" => ("pageup", ROW),
            "down" => ("pagedown", ROW),
            "pageup" | "pagedown" => (key, page(&self.scroll, LINE_HEIGHT * scale(cx)) * ROW),
            "home" | "end" => (key, 0),
            _ => return,
        };
        if let Some(head) = target(key, current, count, step) {
            cx.stop_propagation();
            let side = self.selection.map_or(Side::Hex, |selection| selection.side);
            self.select(head, side, modifiers.shift, cx);
        }
    }

    /// Returns the column and the byte at a position in the window.
    fn hit(&self, position: Point<Pixels>, cx: &App) -> Option<(Side, usize)> {
        let last = self.bytes.content.len().checked_sub(1)?;
        let state = self.scroll.0.borrow();
        let bounds = state.base_handle.bounds();
        let start = bounds.origin + state.base_handle.offset();
        // A 32-bit number is too coarse for the last rows of a large file.
        let height = f64::from(LINE_HEIGHT * scale(cx));
        let row = (f64::from(position.y) - f64::from(start.y)) / height;
        let left = start.x + PADDING.to_pixels(cx.theme().font_size);
        let (side, index) = self.line.hit((position.x - left) / self.character);
        Some((side, (row.max(0.) as usize * ROW + index).min(last)))
    }

    fn press_pointer(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus.focus(window, cx);
        if let Some((side, byte)) = self.hit(event.position, cx) {
            self.is_dragging = true;
            self.select(byte, side, event.modifiers.shift, cx);
        }
    }

    fn move_pointer(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if !event.dragging() {
            // The user released the button outside the window.
            self.is_dragging = false;
            return;
        }
        let Some((side, byte)) = self.hit(event.position, cx) else {
            return;
        };
        if self.selection.is_some_and(|old| old.head != byte) {
            self.select(byte, side, true, cx);
        }
    }

    /// Follows the pointer outside the rows until the user releases the button.
    fn render_drag(cx: &Context<Self>) -> impl IntoElement + use<> {
        let section = cx.weak_entity();
        canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                let moved = section.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase.bubble() {
                        // The listener can outlive the section for one frame.
                        let _ = moved.update(cx, |this, cx| this.move_pointer(event, cx));
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase.bubble() {
                        let _ = section.update(cx, |this, cx| {
                            this.is_dragging = false;
                            cx.notify();
                        });
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }

    fn render_row(&self, row: usize, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let content = &self.bytes.content;
        let start = row * ROW;
        let bytes = &content[start..(start + ROW).min(content.len())];
        let text = self.line.write(self.bytes.start + start as u64, bytes);
        let quiet = HighlightStyle::color(theme.muted_foreground);
        let hidden = hidden_bytes(bytes).map(|bytes| self.line.range(bytes, Side::Text));
        let quiet = std::iter::once(self.line.position())
            .chain(hidden)
            .map(|range| (range, quiet));
        let selected = self.selection.map_or(0..0, Selection::range);
        let selected = selected.start.max(start)..selected.end.min(start + bytes.len());
        let selected = (!selected.is_empty()).then(|| selected.start - start..selected.end - start);
        let selection = HighlightStyle {
            background_color: Some(theme.selection),
            ..HighlightStyle::default()
        };
        let selected = selected.into_iter().flat_map(|bytes| {
            [Side::Hex, Side::Text].map(|side| (self.line.range(bytes.clone(), side), selection))
        });
        let highlights = gpui_kit::combine_highlights(quiet, selected);
        let has_head = self
            .selection
            .is_some_and(|selection| selection.head / ROW == row);
        let text = SharedString::from(text);
        div()
            .id(("bytes-row", row))
            .test_support()
            .role(Role::ListItem)
            .aria_label(text.clone())
            .when(has_head, |this| this.aria_active_descendant())
            .h(LINE_HEIGHT * scale(cx))
            .line_height(LINE_HEIGHT * scale(cx))
            .px(PADDING)
            .flex()
            .items_center()
            .whitespace_nowrap()
            .child(
                div()
                    .flex_none()
                    .child(StyledText::new(text.clone()).with_highlights(highlights))
                    .test_text(text),
            )
            .into_any_element()
    }
}

impl Render for BytesSection {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        if self.bytes.content.is_empty() {
            let message = "There are no bytes";
            return div()
                .px_4()
                .py_1()
                .text_size(BODY)
                .text_color(theme.muted_foreground)
                .child(text!(message))
                .test_text(message)
                .into_any_element();
        }
        let family = theme.mono_font_family.clone();
        let mono: Font = font(family.clone());
        let size = BODY.to_pixels(window.rem_size());
        self.character = text_width("0".repeat(SAMPLE), size, mono, window) / SAMPLE as f32;
        let render = cx.processor(|this, rows: Range<usize>, _, cx| {
            rows.map(|row| this.render_row(row, cx)).collect::<Vec<_>>()
        });
        let rows = uniform_list("rows", self.rows(), render)
            .with_horizontal_sizing_behavior(gpui_kit::ListHorizontalSizingBehavior::Unconstrained)
            .py_1();
        focusable_rows("bytes", rows, &self.scroll, &self.focus, cx)
            .test_support()
            .role(Role::List)
            .aria_label(text_name(&self.bytes.title).to_owned())
            .font_family(family)
            .text_size(BODY)
            .cursor_text()
            .on_key_down(cx.listener(Self::press))
            .on_action(cx.listener(Self::copy_selection))
            .on_action(cx.listener(Self::select_all))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press_pointer))
            .when(self.is_dragging, |this| this.child(Self::render_drag(cx)))
            .into_any_element()
    }
}
