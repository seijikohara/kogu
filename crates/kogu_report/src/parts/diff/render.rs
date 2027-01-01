//! The drawing of the rows.

use std::{collections::HashMap, ops::Range, rc::Rc};

use gpui_kit::{
    AnyElement, App, Context, Div, FontWeight, HighlightStyle, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Render, Role, SharedString, Size,
    StatefulInteractiveElement as _, Styled as _, StyledText, Window,
    base::{TestSupportExt as _, TestTextExt as _},
    component::{ActiveTheme as _, Icon, Sizable as _, h_flex, scroll::Scrollbar, v_flex},
    container_query, div, font,
    prelude::FluentBuilder as _,
    px, text, uniform_list,
};
use kogu_tool::{DiffLine, Tone, format};
use kogu_ui::{
    assets::IconName,
    elements::{button_caption, caption},
    theme::{BODY, ruler_color, tone_color},
};

use super::{DiffSection, LINE_HEIGHT, Place, TITLE, TITLES_HEIGHT, line::Line};
use crate::parts::{
    rows::{focusable_rows, scale},
    text_width,
};

/// The parts of the color behind a changed line and behind its changed characters.
const LINE_OPACITY: f32 = 0.10;
const CHANGE_OPACITY: f32 = 0.30;
/// The number of characters for the measurement of the width.
const SAMPLE: usize = 64;
/// The least number of digits, so that the width stays equal for short texts.
const LEAST_DIGITS: usize = 3;
/// The number of characters for the spaces around the number, for the sign, and for the
/// scroll bar at the right side.
const GUTTER: usize = 6;
/// The width of the mark next to the current change.
const MARK_WIDTH: Pixels = px(3.);
/// A longer line without a break draws only its visible characters, and the section keeps
/// its parts for the next drawing. The unit is bytes.
const LONG_LINE: usize = 1_000;
/// The number of long lines that the section keeps. More lines are rarely in the window.
const LONG_LINES_LIMIT: usize = 200;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Right,
}

/// A line and its parts.
pub struct Shown<'a> {
    line: Line<'a>,
    /// The vector is empty without a break.
    parts: Vec<Range<usize>>,
}

/// The long lines from the last drawings. The calculation for one of them can need some
/// milliseconds, and each of its parts is a row.
pub type LongLines = HashMap<(usize, Side), Rc<Shown<'static>>>;

/// A part of a line on the screen.
struct Piece {
    range: Range<usize>,
    /// The distance from the start of the cell.
    left: Pixels,
}

impl DiffSection {
    fn digits(&self) -> usize {
        let digits = self.content.last_number.checked_ilog10().unwrap_or(0) as usize + 1;
        digits.max(LEAST_DIGITS)
    }

    /// Returns the width of a text without the number and the sign.
    fn text_space(&self, width: Pixels) -> Pixels {
        width / 2. - self.character * (self.digits() + GUTTER) as f32
    }

    /// Divides a line into its parts.
    fn shown<'a>(&self, text: &'a str) -> Shown<'a> {
        let line = Line::new(text);
        let parts = match self.layout {
            Some(Some(wrap)) => line.parts(wrap),
            _ => Vec::new(),
        };
        Shown { line, parts }
    }

    /// Returns a long line of the last drawings, or divides it.
    fn long_line(&self, row: usize, side: Side, text: &str) -> Rc<Shown<'static>> {
        let mut lines = self.long_lines.borrow_mut();
        if lines.len() >= LONG_LINES_LIMIT {
            lines.clear();
        }
        let create = || {
            let Shown { line, parts } = self.shown(text);
            Rc::new(Shown {
                line: line.into_owned(),
                parts,
            })
        };
        lines.entry((row, side)).or_insert_with(create).clone()
    }

    fn shown_line<'a>(&self, row: usize, side: Side, text: &'a str) -> Rc<Shown<'a>> {
        if text.len() > LONG_LINE {
            self.long_line(row, side, text)
        } else {
            Rc::new(self.shown(text))
        }
    }

    /// Selects the characters of a line that a place shows.
    fn piece(&self, shown: &Shown, part: usize, width: Pixels) -> Option<Piece> {
        if let Some(Some(_)) = self.layout {
            return Some(Piece {
                range: shown.parts.get(part)?.clone(),
                left: px(0.),
            });
        }
        let line = &shown.line;
        let offset = self.sideways.offset();
        if line.text.len() <= LONG_LINE {
            return Some(Piece {
                range: 0..line.text.len(),
                left: -offset,
            });
        }
        let first = (offset / self.character) as usize;
        let count = (self.text_space(width) / self.character) as usize + 2;
        let (range, column) = line.visible(first..first + count);
        Some(Piece {
            range,
            left: self.character * column as f32 - offset,
        })
    }

    fn render_cell(&self, number: usize, side: Side, part: usize, width: Pixels, cx: &App) -> Div {
        let row = &self.diff.rows[number];
        let theme = cx.theme();
        let (content, sign, color) = match side {
            Side::Left => (&row.left, "-", tone_color(Tone::Bad, cx)),
            Side::Right => (&row.right, "+", tone_color(Tone::Good, cx)),
        };
        let cell = h_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .when(side == Side::Right, |this| {
                this.border_l_1().border_color(theme.border)
            });
        let Some(content) = content else {
            return cell.bg(theme.muted);
        };
        let is_changed = !row.is_equal;
        let shown = self.shown_line(number, side, &content.text);
        let number = (part == 0).then(|| SharedString::from(content.number.to_string()));
        let sign = (part == 0 && is_changed).then_some(sign);
        let digits = self.character * self.digits() as f32;
        cell.when(is_changed, |this| this.bg(color.opacity(LINE_OPACITY)))
            .child(
                div()
                    .flex_none()
                    .w(digits + self.character)
                    .text_right()
                    .text_color(theme.muted_foreground)
                    .children(number.map(|number| div().child(number.clone()).test_text(number))),
            )
            .child(
                div()
                    .flex_none()
                    .w(self.character * 3.)
                    .text_center()
                    .text_color(color)
                    .font_weight(FontWeight::BOLD)
                    .children(sign.map(|sign| div().child(sign).test_text(sign))),
            )
            .children(self.render_text(
                &shown,
                &content.changes,
                is_changed.then_some(color),
                part,
                width,
            ))
    }

    fn render_text(
        &self,
        shown: &Shown,
        changes: &[Range<usize>],
        color: Option<Hsla>,
        part: usize,
        width: Pixels,
    ) -> Option<Div> {
        let line = &shown.line;
        let piece = self.piece(shown, part, width)?;
        let style = |color: Hsla| HighlightStyle {
            background_color: Some(color.opacity(CHANGE_OPACITY)),
            ..HighlightStyle::default()
        };
        // An equal line can have differences that the comparison ignored.
        let changes = color.into_iter().flat_map(|color| {
            let ranges = changes.iter().map(|change| line.range(change));
            ranges.map(move |range| (range, style(color)))
        });
        let start = piece.range.start;
        let changes = changes.filter_map(|(range, style)| {
            let range = range.start.max(start)..range.end.min(piece.range.end);
            (!range.is_empty()).then(|| (range.start - start..range.end - start, style))
        });
        let text = SharedString::from(line.text[piece.range.clone()].to_owned());
        let styled = StyledText::new(text.clone()).with_highlights(changes);
        Some(
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_hidden()
                .relative()
                .child(
                    div()
                        .absolute()
                        .left(piece.left)
                        .child(styled)
                        .test_text(text),
                ),
        )
    }

    /// Describes the characters that a place shows for VoiceOver.
    fn describe(&self, number: usize, part: usize, width: Pixels) -> SharedString {
        let row = &self.diff.rows[number];
        let describe = |side: Side, line: &DiffLine| {
            let shown = self.shown_line(number, side, &line.text);
            let range = self
                .piece(&shown, part, width)
                .map_or(0..0, |piece| piece.range);
            let text = &shown.line.text[range];
            match part {
                0 => Some(format!("{}: {text}", line.number)),
                // The other side can have more parts.
                _ => (!text.is_empty()).then(|| text.to_owned()),
            }
        };
        let left = row.left.as_ref();
        let right = row.right.as_ref();
        let texts = (
            left.and_then(|line| describe(Side::Left, line)),
            right.and_then(|line| describe(Side::Right, line)),
        );
        let text = match (texts, left.zip(right)) {
            ((Some(left), Some(right)), _) if left == right && (row.is_equal || part > 0) => left,
            ((Some(_), Some(right)), Some((line, other)))
                if row.is_equal && line.text == other.text =>
            {
                format!("{} and {right}", line.number)
            }
            // The comparison ignored the difference.
            ((Some(left), Some(right)), _) if row.is_equal => format!("{left}, equal to {right}"),
            ((Some(left), Some(right)), _) => format!("{left}, changed to {right}"),
            ((Some(text), None) | (None, Some(text)), _) if row.is_equal || part > 0 => text,
            ((Some(left), None), _) => format!("Removed {left}"),
            ((None, Some(right)), _) => format!("Added {right}"),
            ((None, None), _) => String::new(),
        };
        text.into()
    }

    fn render_place(&self, index: usize, width: Pixels, cx: &Context<Self>) -> Option<AnyElement> {
        let (row, part) = match self.places.get(index)? {
            Place::Row { row, part } => (*row, *part),
            Place::Fold(rows) => return Some(Self::render_fold(index, rows, cx)),
        };
        self.diff.rows.get(row)?;
        let is_current = self.current.is_some() && self.content.change_at(row) == self.current;
        let cells = [Side::Left, Side::Right].map(|side| {
            let id = match side {
                Side::Left => "left",
                Side::Right => "right",
            };
            let cell = self.render_cell(row, side, part, width, cx);
            cell.id(id).test_support()
        });
        let place = h_flex()
            .id(("place", index))
            .test_support()
            .role(Role::ListItem)
            .aria_label(self.describe(row, part, width))
            .relative()
            .w_full()
            .h(LINE_HEIGHT * scale(cx))
            .children(cells)
            .when(is_current, |this| {
                let mark = div().absolute().left_0().top_0().bottom_0();
                this.child(mark.w(MARK_WIDTH).bg(ruler_color(cx)))
            });
        Some(place.into_any_element())
    }

    fn render_fold(index: usize, rows: &Range<usize>, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let start = rows.start;
        let text = SharedString::from(format::count(rows.len(), "equal line"));
        let ring = theme.ring;
        h_flex()
            .id(("place", index))
            .test_support()
            .role(Role::Button)
            .aria_label(format!("Show {text}"))
            .tab_index(0)
            .w_full()
            .h(LINE_HEIGHT * scale(cx))
            .justify_center()
            .gap_2()
            .bg(theme.muted)
            .border_1()
            .border_color(ring.opacity(0.))
            .focus_visible(move |style| style.border_color(ring))
            .hover(|style| style.bg(theme.list_hover))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.opened.insert(start);
                this.arrange(cx);
            }))
            .child(
                Icon::new(IconName::ChevronsUpDown)
                    .xsmall()
                    .text_color(theme.muted_foreground),
            )
            .child(
                button_caption(text.clone(), cx)
                    .font_family(theme.font_family.clone())
                    .test_text(text),
            )
            .into_any_element()
    }

    fn render_titles(&self, cx: &App) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let title = |id: &'static str, title: &str| {
            let title = SharedString::from(title.to_owned());
            let text = caption(title.clone(), cx).truncate().test_text(title);
            div().id(id).flex_1().min_w_0().px_4().child(text)
        };
        h_flex()
            .flex_none()
            .h(TITLES_HEIGHT * scale(cx))
            .border_b_1()
            .border_color(theme.border)
            .child(title("left-title", &self.diff.left))
            .child(title("right-title", &self.diff.right))
    }

    /// Creates the rows for the size of the window.
    fn render_rows(
        &mut self,
        size: Size<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let family = cx.theme().mono_font_family.clone();
        let text_size = BODY.to_pixels(window.rem_size());
        let sample = "0".repeat(SAMPLE);
        self.character =
            text_width(sample, text_size, font(family.clone()), window) / SAMPLE as f32;
        // The lines that show the focus are at both sides.
        let width = size.width - px(2.);
        let space = self.text_space(width);
        self.create_places((space / self.character) as usize, cx);
        let hidden = if self.is_wrapped {
            px(0.)
        } else {
            self.character * (self.content.width + 1) as f32 - space
        };
        let viewport = self.scroll.0.borrow().base_handle.bounds();
        self.sideways.set_space(viewport, hidden);
        let render = cx.processor(move |this, range: Range<usize>, _, cx| {
            let places = range.filter_map(|index| this.render_place(index, width, cx));
            places.collect::<Vec<_>>()
        });
        let rows = uniform_list("rows", self.places.len(), render);
        focusable_rows("diff", rows, &self.scroll, &self.focus, cx)
            .test_support()
            .role(Role::List)
            .aria_label(TITLE)
            .font_family(family)
            .text_size(BODY)
            .line_height(LINE_HEIGHT * scale(cx))
            .whitespace_nowrap()
            .on_key_down(cx.listener(Self::press))
            .on_scroll(cx.listener(Self::scroll_sideways))
            .when(hidden > px(0.), |this| {
                this.child(Scrollbar::horizontal(&self.sideways).id("sideways"))
            })
            .into_any_element()
    }
}

impl Render for DiffSection {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.diff.rows.is_empty() {
            let message = "Both texts are empty";
            return div()
                .px_4()
                .py_1()
                .text_size(BODY)
                .text_color(cx.theme().muted_foreground)
                .child(text!(message))
                .test_text(message)
                .into_any_element();
        }
        let section = cx.entity();
        let rows = container_query(move |size, window, cx| {
            section.update(cx, |this, cx| this.render_rows(size, window, cx))
        });
        v_flex()
            .size_full()
            .child(self.render_titles(cx))
            .child(div().flex_1().min_h_0().child(rows))
            .into_any_element()
    }
}
