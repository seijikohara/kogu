//! A table that the user can sort, filter, and copy.

mod format;
mod grid;
mod rows;

use std::sync::Arc;

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, Focusable as _, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Render, SharedString, Styled as _, Subscription, Task,
    Window,
    base::TestSupportExt as _,
    component::{
        ActiveTheme as _, Sizable as _, Theme, h_flex,
        input::{Copy, Input, InputEvent, InputState},
        menu::{DropdownMenu as _, PopupMenuItem},
        table::{DataTable, TableEvent, TableState},
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use kogu_tool::{Table, format as text_format};
use kogu_ui::{
    assets::IconName,
    elements::{icon_button, quiet_icon},
};

use self::{
    format::Format,
    grid::{Delegate, HEADER_HEIGHT},
    rows::{Order, arrange},
};
use crate::{
    actions::{copy_button, copy_text, create_text, save, save_button, use_button},
    parts::rows::{ROW_HEIGHT, scale},
    section::{Content as _, Findable, Header, Host, PartOf, Section},
};

/// A shorter table has no filter, because the user sees all rows.
const FILTERED_ROWS: usize = 20;
const FILTER_HEIGHT: Pixels = px(36.);
/// The space for the horizontal scroll bar.
const EXTRA_HEIGHT: Pixels = px(12.);
/// The height of an empty table as a number of rows. The message needs the space.
const LEAST_ROWS: usize = 2;

pub struct TableSection {
    /// The newest content. The grid shows the previous one until its rows are in order.
    table: PartOf<Table>,
    host: Host,
    grid: Entity<TableState<Delegate>>,
    filter: Entity<InputState>,
    /// Whether the user asked for the filter of a short table.
    shows_filter: bool,
    /// A new order replaces the task, so an old result cannot arrive late.
    task: Option<Task<()>>,
    _subscriptions: [Subscription; 3],
}

impl Section for TableSection {
    type Content = Table;
    const IS_LARGE: bool = true;

    fn new(table: PartOf<Table>, host: Host, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let delegate = Delegate::new(table.clone(), cx.weak_entity(), window, cx);
        let grid = cx.new(|cx| {
            TableState::new(delegate, window, cx)
                .multiple(true)
                .col_selectable(false)
                .col_movable(false)
                // The headers of the library have another order of the directions.
                .sortable(false)
        });
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder("Filter the rows"));
        let subscriptions = [
            cx.subscribe(&grid, |this, _, event, cx| {
                if let TableEvent::ColumnWidthsChanged(widths) = event {
                    this.grid.update(cx, |grid, cx| {
                        let scale = scale(cx);
                        grid.delegate_mut().set_widths(widths, scale);
                    });
                }
            }),
            cx.subscribe(&filter, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.arrange(true, cx);
                }
            }),
            // A larger text needs wider columns.
            cx.observe_global::<Theme>(|this, cx| this.grid.update(cx, TableState::refresh)),
        ];
        Self {
            table,
            host,
            grid,
            filter,
            shows_filter: false,
            task: None,
            _subscriptions: subscriptions,
        }
    }

    fn update(&mut self, table: PartOf<Table>, window: &mut Window, cx: &mut Context<Self>) {
        self.table = table;
        self.grid.update(cx, |grid, cx| {
            let table = &self.table;
            grid.delegate_mut().prepare(table, window, cx);
        });
        self.arrange(false, cx);
    }

    fn header(&self, _: &mut Window, cx: &mut Context<Self>) -> Header {
        let name = self.name();
        let copy = copy_button(&name).on_click(cx.listener(|this, _, window, cx| {
            this.copy(Format::Tabs, window, cx);
        }));
        let section = cx.weak_entity();
        let formats = icon_button(
            "formats",
            IconName::ChevronDown,
            format!("Copy {name} in another format"),
        )
        .dropdown_menu(move |menu, _, _| {
            let item = |label, format| {
                let section = section.clone();
                PopupMenuItem::new(label).on_click(move |_, window, cx| {
                    // The menu can stay open after the end of the view.
                    let _ = section.update(cx, |this, cx| this.copy(format, window, cx));
                })
            };
            menu.item(item("Copy as CSV", Format::Csv))
                .item(item("Copy as Markdown", Format::Markdown))
        });
        let save = save_button(&name).on_click(cx.listener(|this, _, window, cx| {
            let grid = this.grid.read(cx).delegate();
            let (table, rows) = (grid.table.clone(), grid.rows.clone());
            let content = move || format::write(&table, &rows, Format::Csv, true);
            save(&this.file_name(), false, content, window, cx);
        }));
        let use_table = use_button(&name).on_click(cx.listener(|this, _, window, cx| {
            let host = this.host.clone();
            let rows = this.grid.read(cx).delegate().rows.clone();
            this.write(rows, Format::Csv, true, window, cx, move |text, _, cx| {
                host.use_text(text, false, cx);
            });
        }));
        Header {
            title: self.table.title(),
            info: self.info(cx),
            actions: vec![
                copy.into_any_element(),
                formats.into_any_element(),
                save.into_any_element(),
                use_table.into_any_element(),
            ],
        }
    }

    fn content_height(&self, _: &Window, cx: &App) -> Pixels {
        // The height does not depend on the filter. The parts below would move otherwise.
        let rows = self.table.rows.len().max(LEAST_ROWS);
        let filter = if self.has_filter(cx) {
            FILTER_HEIGHT
        } else {
            px(0.)
        };
        (filter + HEADER_HEIGHT + ROW_HEIGHT * rows as f32) * scale(cx) + EXTRA_HEIGHT
    }

    fn findable(&self, _: &App) -> Option<Findable> {
        (!self.table.rows.is_empty()).then_some(Findable::Rows)
    }

    fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shows_filter = true;
        self.filter.update(cx, |filter, cx| {
            filter.focus(window, cx);
            filter.select_all(window, cx);
        });
        cx.notify();
    }
}

impl TableSection {
    /// Returns the name for the messages and the labels.
    fn name(&self) -> SharedString {
        if self.table.title.is_empty() {
            "the table".into()
        } else {
            self.table.title()
        }
    }

    fn file_name(&self) -> String {
        let title = match self.table.title.as_str() {
            "" => "Table",
            title => title,
        };
        // macOS uses both characters as separators.
        format!("{}.csv", title.replace(['/', ':'], "-"))
    }

    fn info(&self, cx: &App) -> SharedString {
        let grid = self.grid.read(cx).delegate();
        let (visible, all) = (grid.rows.len(), grid.table.rows.len());
        let rows = text_format::count(all, "row");
        if visible == all {
            rows.into()
        } else {
            format!("{} of {rows}", text_format::number(visible as u64)).into()
        }
    }

    fn has_filter(&self, cx: &App) -> bool {
        self.shows_filter
            || self.table.rows.len() >= FILTERED_ROWS
            || !self.filter.read(cx).value().is_empty()
    }

    /// Changes the order from ascending to descending, and then to the order of the tool.
    fn sort_by(&mut self, column: usize, cx: &mut Context<Self>) {
        self.grid.update(cx, |grid, _| {
            let order = &mut grid.delegate_mut().order;
            let previous = order.filter(|order| order.column == column);
            *order = match previous {
                Some(previous) if previous.is_descending => None,
                _ => Some(Order {
                    column,
                    is_descending: previous.is_some(),
                }),
            };
        });
        self.arrange(true, cx);
    }

    /// Selects and sorts the rows in the background, and shows them.
    fn arrange(&mut self, is_at_top: bool, cx: &mut Context<Self>) {
        let table = self.table.clone();
        let query = self.filter.read(cx).value();
        let order = self.grid.read(cx).delegate().order;
        if query.is_empty() && order.is_none() {
            self.task = None;
            self.show_rows(arrange(&table, "", None), is_at_top, cx);
            return;
        }
        let rows = cx.background_spawn(async move { arrange(&table, &query, order) });
        self.task = Some(cx.spawn(async move |this, cx| {
            let rows = rows.await;
            // The owner can remove the result before the end of the task.
            let _ = this.update(cx, |this, cx| this.show_rows(rows, is_at_top, cx));
        }));
    }

    fn show_rows(&mut self, rows: Arc<[u32]>, is_at_top: bool, cx: &mut Context<Self>) {
        let table = self.table.clone();
        self.grid.update(cx, |grid, cx| {
            // The numbers of the selected rows belong to the previous content.
            if !grid.delegate().table.is_same(&table) {
                grid.clear_selection(cx);
            }
            grid.delegate_mut().table = table;
            grid.delegate_mut().rows = rows;
            grid.refresh(cx);
            if is_at_top {
                grid.scroll_to_row(0, cx);
            }
        });
        cx.notify();
    }

    /// Writes rows in the background, and gives the text to a function.
    fn write(
        &self,
        rows: Arc<[u32]>,
        format: Format,
        has_header: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(String, &mut Window, &mut App) + 'static,
    ) {
        let table = self.grid.read(cx).delegate().table.clone();
        let content = move || format::write(&table, &rows, format, has_header);
        create_text(content, window, cx, then);
    }

    /// Copies the visible rows with the titles of the columns.
    fn copy(&self, format: Format, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.name();
        let rows = self.grid.read(cx).delegate().rows.clone();
        self.write(rows, format, true, window, cx, move |text, window, cx| {
            copy_text(&text, &name, false, window, cx);
        });
    }

    fn copy_selection(&mut self, _: &Copy, window: &mut Window, cx: &mut Context<Self>) {
        let grid = self.grid.read(cx);
        let visible = &grid.delegate().rows;
        let rows = grid.selected_rows(cx);
        let rows: Arc<[u32]> = rows
            .iter()
            .filter_map(|row| visible.get(*row).copied())
            .collect();
        if rows.is_empty() || !grid.focus_handle(cx).contains_focused(window, cx) {
            cx.propagate();
            return;
        }
        let name = text_format::count(rows.len(), "row");
        self.write(
            rows,
            Format::Tabs,
            false,
            window,
            cx,
            move |text, window, cx| {
                copy_text(&text, &name, false, window, cx);
            },
        );
    }

    fn render_filter(&self, cx: &App) -> AnyElement {
        let label = format!("Filter {}", self.name());
        h_flex()
            .flex_none()
            .h(FILTER_HEIGHT * scale(cx))
            .px_4()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                Input::new(&self.filter)
                    .small()
                    .cleanable(true)
                    .prefix(quiet_icon(IconName::ListFilter, cx))
                    .aria_label(label),
            )
            .into_any_element()
    }
}

impl Render for TableSection {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scale = scale(cx);
        v_flex()
            .id("rows")
            .test_support()
            .size_full()
            .on_action(cx.listener(Self::copy_selection))
            .when(self.has_filter(cx), |this| {
                this.child(self.render_filter(cx))
            })
            .child(
                div().flex_1().min_h_0().child(
                    DataTable::new(&self.grid)
                        .accessibility_label(self.name())
                        .with_size(gpui_kit::component::Size::Size(ROW_HEIGHT * scale))
                        .header_row_height(HEADER_HEIGHT * scale)
                        .bordered(false),
                ),
            )
    }
}
