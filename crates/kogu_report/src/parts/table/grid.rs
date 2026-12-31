//! The cells of a table. The grid draws only the visible ones.

use std::{borrow::Cow, sync::Arc};

use gpui_kit::{
    App, Context, FontFeatures, IntoElement, ParentElement as _, Pixels, SharedString, Styled as _,
    WeakEntity, Window,
    base::TestTextExt as _,
    component::{
        ActiveTheme as _, Icon, SelectionKey, Sizable as _, Size,
        button::{Button, ButtonVariants as _},
        h_flex,
        table::{Column, TableDelegate, TableState},
    },
    div, font,
    prelude::FluentBuilder as _,
    px,
};
use kogu_tool::{Cell, Table, Tone};
use kogu_ui::{
    assets::IconName,
    theme::{BODY, tone_color, tone_icon},
};

use super::{
    TableSection,
    rows::{Order, arrange},
};
use crate::{parts::text_width, section::PartOf};

pub const ROW_HEIGHT: Pixels = px(28.);
pub const HEADER_HEIGHT: Pixels = px(32.);
/// The text size of the heights and the widths in the module.
const NORMAL_TEXT_SIZE: Pixels = px(16.);
/// The space on both sides of a value. The first column aligns with the title of the part.
const CELL_PADDING: Pixels = px(8.);
const EDGE_PADDING: Pixels = px(16.);
/// The space for the icon of an order.
const ORDER_WIDTH: Pixels = px(20.);
/// The space for the icon of a meaning.
const TONE_WIDTH: Pixels = px(20.);
/// The widths of a column before the user changes them.
const WIDTHS: (Pixels, Pixels) = (px(64.), px(320.));
const LEAST_WIDTH: Pixels = px(40.);
/// The number of rows that decide the width of a column.
const MEASURED_ROWS: usize = 100;
/// The part of a long value that a cell shows. The text system shapes the complete text
/// otherwise.
const VISIBLE_CHARACTERS: usize = 200;

pub struct Delegate {
    pub table: PartOf<Table>,
    /// The numbers of the visible rows.
    pub rows: Arc<[u32]>,
    pub order: Option<Order>,
    section: WeakEntity<TableSection>,
    /// The widths for the normal text size.
    widths: Vec<Pixels>,
    has_user_widths: bool,
}

/// Returns the size of the text as a part of the normal size.
pub fn scale(cx: &App) -> f32 {
    cx.theme().font_size / NORMAL_TEXT_SIZE
}

/// Returns the visible part of a value in one line.
fn visible_text(text: &str) -> Cow<'_, str> {
    let is_control = |character: char| character.is_control();
    let end = text.char_indices().nth(VISIBLE_CHARACTERS);
    let start = &text[..end.map_or(text.len(), |(end, _)| end)];
    if start.contains(is_control) {
        Cow::Owned(start.replace(is_control, " "))
    } else {
        Cow::Borrowed(start)
    }
}

impl Delegate {
    pub fn new(
        table: PartOf<Table>,
        section: WeakEntity<TableSection>,
        window: &Window,
        cx: &App,
    ) -> Self {
        Self {
            rows: arrange(&table, "", None),
            order: None,
            section,
            widths: widths(&table, window, cx),
            has_user_widths: false,
            table,
        }
    }

    /// Prepares the columns for a new content.
    pub fn prepare(&mut self, table: &Table, window: &Window, cx: &App) {
        let is_same = self.table.columns == table.columns;
        if !is_same {
            self.order = None;
            self.has_user_widths = false;
        }
        if self.has_user_widths {
            return;
        }
        let mut widths = widths(table, window, cx);
        if is_same {
            // Columns that become narrower would move during each input of the user.
            for (width, previous) in widths.iter_mut().zip(&self.widths) {
                *width = (*width).max(*previous);
            }
        }
        self.widths = widths;
    }

    /// Keeps the widths that the user selected.
    pub fn set_widths(&mut self, widths: &[Pixels], scale: f32) {
        self.widths = widths.iter().map(|width| *width / scale).collect();
        self.has_user_widths = true;
    }

    fn cell(&self, row: usize, column: usize) -> Option<&Cell> {
        let row = *self.rows.get(row)?;
        self.table.rows.get(row as usize)?.get(column)
    }
}

/// The space before and after the values of a column.
fn paddings(column: usize, scale: f32) -> (Pixels, Pixels) {
    let start = if column == 0 {
        EDGE_PADDING
    } else {
        CELL_PADDING
    };
    (start * scale, CELL_PADDING * scale)
}

/// Returns a width for each column that shows its first values completely.
fn widths(table: &Table, window: &Window, cx: &App) -> Vec<Pixels> {
    let fit = |index| fit(table, index, window, cx).clamp(WIDTHS.0, WIDTHS.1);
    (0..table.columns.len()).map(fit).collect()
}

/// Returns the width of the title and of the longest value in the first rows.
fn fit(table: &Table, index: usize, window: &Window, cx: &App) -> Pixels {
    let column = &table.columns[index];
    let size = BODY.to_pixels(NORMAL_TEXT_SIZE);
    let plain = font(cx.theme().font_family.clone());
    let value_font = if column.is_code {
        font(cx.theme().mono_font_family.clone())
    } else {
        plain.clone()
    };
    let title = visible_text(&column.title).into_owned();
    let title = text_width(title, size, plain, window) + ORDER_WIDTH;
    let cells = table.rows.iter().take(MEASURED_ROWS);
    let cells = cells.filter_map(|row| row.get(index));
    // Only one value needs an exact measurement. A wide character has more bytes.
    let longest = cells.max_by_key(|cell| visible_text(&cell.text).len());
    let value = longest.map_or(px(0.), |cell| {
        let text = visible_text(&cell.text).into_owned();
        text_width(text, size, value_font, window)
    });
    let has_tone = |row: &Vec<Cell>| row.get(index).is_some_and(|cell| cell.tone != Tone::Plain);
    let has_tone = table.rows.iter().take(MEASURED_ROWS).any(has_tone);
    let value = value + if has_tone { TONE_WIDTH } else { px(0.) };
    let (start, end) = paddings(index, 1.);
    (title.max(value) + start + end).ceil() + px(1.)
}

impl TableDelegate for Delegate {
    fn columns_count(&self, _: &App) -> usize {
        self.table.columns.len()
    }

    fn rows_count(&self, _: &App) -> usize {
        self.rows.len()
    }

    fn column(&self, index: usize, cx: &App) -> Column {
        let Some(column) = self.table.columns.get(index) else {
            return Column::new("", "");
        };
        let width = self.widths.get(index).copied().unwrap_or(WIDTHS.0) * scale(cx);
        let least = if self.fill_column(index, cx) {
            width
        } else {
            LEAST_WIDTH
        };
        // Two columns can have the same title.
        Column::new(index.to_string(), column.title.clone())
            .width(width)
            .min_width(least)
            .p_0()
    }

    /// The last column uses the remaining width until the user changes a width.
    fn fill_column(&self, index: usize, _: &App) -> bool {
        let is_last = index + 1 == self.table.columns.len();
        is_last && !self.has_user_widths && !self.table.columns[index].is_number
    }

    fn fit_column(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> Option<Pixels> {
        Some(fit(&self.table, index, window, cx) * scale(cx))
    }

    fn row_key(&self, row: usize, _: &App) -> Option<SelectionKey> {
        self.rows.get(row).map(|row| (*row as usize).into())
    }

    fn render_th(
        &mut self,
        index: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let Some(column) = self.table.columns.get(index) else {
            return div().into_any_element();
        };
        let order = self.order.filter(|order| order.column == index);
        let (icon, state) = match order {
            Some(order) if order.is_descending => (Some(IconName::ArrowDown), ", descending"),
            Some(_) => (Some(IconName::ArrowUp), ", ascending"),
            None => (None, ""),
        };
        let section = self.section.clone();
        let (start, end) = paddings(index, scale(cx));
        h_flex()
            .size_full()
            .min_w_0()
            .pl(start - end)
            .when(column.is_number, |this| {
                // The library adds the padding of a cell for its own icon.
                let padding = Size::Size(ROW_HEIGHT).table_cell_padding().right;
                this.justify_end().relative().left(padding)
            })
            .child(
                Button::new(("sort", index))
                    .ghost()
                    .small()
                    .min_w_0()
                    .px(end)
                    .label(visible_text(&column.title).into_owned())
                    .children(icon.map(|icon| Icon::new(icon).xsmall().flex_none()))
                    .accessibility_label(format!("Sort by {}{state}", column.title))
                    .on_click(move |_, _, cx| {
                        // The view can be closed at the same time.
                        let _ = section.update(cx, |section, cx| section.sort_by(index, cx));
                    }),
            )
            .into_any_element()
    }

    fn render_td(
        &mut self,
        row: usize,
        index: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let column = self.table.columns.get(index);
        let (Some(cell), Some(column)) = (self.cell(row, index), column) else {
            return div().into_any_element();
        };
        let text = SharedString::from(visible_text(&cell.text).into_owned());
        let color = tone_color(cell.tone, cx);
        let (start, end) = paddings(index, scale(cx));
        h_flex()
            .size_full()
            .min_w_0()
            .gap_1p5()
            .pl(start)
            .pr(end)
            .text_size(BODY)
            .when(column.is_code, |this| {
                this.font_family(cx.theme().mono_font_family.clone())
            })
            .when(column.is_number, |this| {
                this.justify_end().font_features(equal_digits())
            })
            .children(
                tone_icon(cell.tone)
                    .map(|icon| Icon::new(icon).xsmall().flex_none().text_color(color)),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(color)
                    .child(text.clone())
                    .test_text(text),
            )
            .into_any_element()
    }

    fn cell_label(&self, row: usize, column: usize, _: &App) -> Option<SharedString> {
        let text = visible_text(&self.cell(row, column)?.text).into_owned();
        Some(text.into())
    }

    fn render_empty(
        &mut self,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let message = if self.table.rows.is_empty() {
            "The table has no rows"
        } else {
            "No row contains the filter"
        };
        div()
            .w_full()
            .px_4()
            .py_2()
            .text_size(BODY)
            .text_color(cx.theme().muted_foreground)
            .child(message)
            .test_text(message)
    }
}

/// Returns the font features for digits with the same width.
fn equal_digits() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".to_owned(), 1)]))
}
