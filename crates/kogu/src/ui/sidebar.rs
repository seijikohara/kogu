//! The list with the favorites and all tools.

use std::{
    collections::{BTreeMap, HashSet},
    ops::Range,
    sync::Arc,
};

use gpui_kit::{
    AnyElement, App, ClickEvent, Context, EventEmitter, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Role, ScrollStrategy, StatefulInteractiveElement as _,
    Styled as _, UniformListScrollHandle, Window,
    base::TestSupportExt as _,
    component::{
        ActiveTheme as _, Icon, Sizable as _, StyledExt as _, button::Button, h_flex, kbd::Kbd,
        list::ListItem, scroll::Scrollbar, tooltip::Tooltip, v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px, rems, uniform_list,
};
use kogu_tool::{Group, Tone, Tool};
use kogu_ui::{
    assets::IconName,
    elements::{caption, quiet_icon},
    theme::{BODY, CAPTION, ruler_color, tone_color},
};

use crate::{
    actions::{
        Collapse, Confirm, Expand, FindTool, LIST_CONTEXT, SelectNext, SelectPrevious,
        WINDOW_CONTEXT, dispatch,
    },
    catalog::{Catalog, icon_of},
    settings::Settings,
};

/// The height of a row grows with the text.
const ROW_HEIGHT: f32 = 1.75;
/// The size of the mark at a tool that works in the background.
const ACTIVE_SIZE: f32 = 0.5;
/// The width of the yellow mark at the open tool, in pixels.
const MARK_WIDTH: f32 = 3.;

/// What the user wants to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidebarEvent {
    Open(&'static str),
}

/// What a tool does in the background.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    /// The tool keeps a connection or a watch open until the user stops it.
    Active,
    /// The tool works on its result.
    Running,
}

/// A part of the list that the user can close.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    Favorites,
    Tools(Group),
}

/// Identifies a row. A favorite tool has two rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub section: Section,
    /// `None` is the title of the section.
    pub tool: Option<&'static str>,
}

struct Row {
    key: Key,
    tool: Option<Arc<dyn Tool>>,
}

pub struct Sidebar {
    catalog: Catalog,
    focus: FocusHandle,
    closed: HashSet<Section>,
    /// The row for the arrow keys.
    cursor: Option<Key>,
    /// The row of the open tool.
    shown: Option<Key>,
    scroll: UniformListScrollHandle,
    /// The tools that work in the background.
    active: BTreeMap<&'static str, Activity>,
}

impl EventEmitter<SidebarEvent> for Sidebar {}

impl Section {
    fn label(self) -> &'static str {
        match self {
            Self::Favorites => "Favorites",
            Self::Tools(group) => group.label(),
        }
    }
}

impl Sidebar {
    pub fn new(catalog: Catalog, cx: &mut Context<Self>) -> Self {
        cx.observe_global::<Settings>(|_, cx| cx.notify()).detach();
        Self {
            catalog,
            focus: cx.focus_handle(),
            closed: HashSet::new(),
            cursor: None,
            shown: None,
            scroll: UniformListScrollHandle::new(),
            active: BTreeMap::new(),
        }
    }

    /// Marks a tool that works, also while another page is visible.
    pub fn set_activity(
        &mut self,
        tool: &'static str,
        activity: Option<Activity>,
        cx: &mut Context<Self>,
    ) {
        let before = match activity {
            Some(activity) => self.active.insert(tool, activity),
            None => self.active.remove(tool),
        };
        if before != activity {
            cx.notify();
        }
    }

    /// Marks the open tool, or no tool on the start page.
    pub fn mark(&mut self, tool: Option<&'static str>, cx: &mut Context<Self>) {
        let shown = tool.and_then(|id| {
            // A favorite keeps the mark if the user opened it from the favorites.
            let cursor = self.cursor.filter(|cursor| cursor.tool == Some(id));
            let group = self.catalog.find(id)?.info().group;
            let in_group = Key {
                section: Section::Tools(group),
                tool: Some(id),
            };
            Some(cursor.unwrap_or(in_group))
        });
        self.shown = shown;
        self.cursor = shown.or(self.cursor);
        self.show_cursor(cx);
        cx.notify();
    }

    /// Moves the keyboard focus to the list.
    pub fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        if self.cursor.is_none() {
            self.cursor = self.rows(cx).first().map(|row| row.key);
        }
        cx.notify();
    }

    /// Returns the visible rows from the top to the bottom.
    pub fn keys(&self, cx: &App) -> Vec<Key> {
        self.rows(cx).iter().map(|row| row.key).collect()
    }

    /// Returns the row for the arrow keys.
    pub fn cursor(&self) -> Option<Key> {
        self.cursor
    }

    fn rows(&self, cx: &App) -> Vec<Row> {
        let favorites = Settings::get(cx)
            .favorites
            .iter()
            .filter_map(|id| self.catalog.find(id).cloned())
            .collect();
        let groups = Group::ALL.map(|group| {
            let tools = self.catalog.of_group(group).cloned().collect();
            (Section::Tools(group), tools)
        });
        let sections: [(Section, Vec<Arc<dyn Tool>>); 1] = [(Section::Favorites, favorites)];
        let mut rows = Vec::new();
        for (section, tools) in sections.into_iter().chain(groups) {
            if tools.is_empty() {
                continue;
            }
            let key = |tool| Key { section, tool };
            rows.push(Row {
                key: key(None),
                tool: None,
            });
            if !self.closed.contains(&section) {
                rows.extend(tools.into_iter().map(|tool| Row {
                    key: key(Some(tool.info().id)),
                    tool: Some(tool),
                }));
            }
        }
        rows
    }

    fn position(&self, cx: &App) -> Option<usize> {
        let cursor = self.cursor?;
        self.rows(cx).iter().position(|row| row.key == cursor)
    }

    fn show_cursor(&self, cx: &App) {
        if let Some(position) = self.position(cx) {
            self.scroll
                .scroll_to_item(position, ScrollStrategy::Nearest);
        }
    }

    fn step(&mut self, is_down: bool, cx: &mut Context<Self>) {
        let rows = self.rows(cx);
        let last = rows.len().saturating_sub(1);
        let position = match self.position(cx) {
            Some(position) if is_down => (position + 1).min(last),
            Some(position) => position.saturating_sub(1),
            None => 0,
        };
        self.cursor = rows.get(position).map(|row| row.key);
        self.show_cursor(cx);
        cx.notify();
    }

    /// Opens a tool, or opens and closes a section.
    fn activate(&mut self, key: Key, cx: &mut Context<Self>) {
        self.cursor = Some(key);
        match key.tool {
            Some(tool) => cx.emit(SidebarEvent::Open(tool)),
            None => self.set_open(key.section, self.closed.contains(&key.section), cx),
        }
        cx.notify();
    }

    fn set_open(&mut self, section: Section, is_open: bool, cx: &mut Context<Self>) {
        if is_open {
            self.closed.remove(&section);
        } else {
            self.closed.insert(section);
        }
        cx.notify();
    }

    fn expand(&mut self, cx: &mut Context<Self>) {
        if let Some(Key {
            section,
            tool: None,
        }) = self.cursor
        {
            self.set_open(section, true, cx);
        }
    }

    /// Goes from a tool to the title of its section, and closes a section.
    fn collapse(&mut self, cx: &mut Context<Self>) {
        let Some(cursor) = self.cursor else { return };
        if cursor.tool.is_none() {
            self.set_open(cursor.section, false, cx);
        }
        self.cursor = Some(Key {
            tool: None,
            ..cursor
        });
        self.show_cursor(cx);
        cx.notify();
    }

    fn render_row(
        &self,
        position: usize,
        row: &Row,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let key = row.key;
        let is_shown = self.shown == Some(key);
        let has_cursor = self.cursor == Some(key) && self.focus.is_focused(window);
        let line = h_flex().size_full().min_w_0().gap_2().pr_2().pl_2();
        let (content, label) = match &row.tool {
            Some(tool) => {
                let info = tool.info();
                let activity = self.active.get(info.id).copied();
                let icon = Icon::new(icon_of(info)).small();
                let line = line
                    .text_size(BODY)
                    .child(if is_shown {
                        icon
                    } else {
                        icon.text_color(theme.muted_foreground)
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .when(is_shown, |this| this.font_medium())
                            .child(info.name),
                    )
                    .children(activity.map(|activity| activity_mark(info.id, activity, cx)));
                let label = match activity {
                    Some(Activity::Active) => format!("{}, active", info.name),
                    Some(Activity::Running) => format!("{}, running", info.name),
                    None => info.name.to_owned(),
                };
                (line, label)
            }
            None => {
                let is_open = !self.closed.contains(&key.section);
                let icon = if is_open {
                    IconName::ChevronDown
                } else {
                    IconName::ChevronRight
                };
                let label = key.section.label();
                let line = line
                    .text_size(CAPTION)
                    .font_medium()
                    .text_color(theme.muted_foreground)
                    .child(div().flex_1().min_w_0().truncate().child(label))
                    .child(quiet_icon(icon, cx).xsmall());
                (line, label.to_owned())
            }
        };
        let item = ListItem::new(("row", position))
            .w_full()
            .h_full()
            .p_0()
            .rounded(theme.radius)
            .selected(is_shown)
            .accessibility_label(label)
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.focus.focus(window, cx);
                this.activate(key, cx);
            }))
            .child(content);
        div()
            .relative()
            .w_full()
            .h(rems(ROW_HEIGHT))
            .px_2()
            .child(item)
            .when(is_shown, |this| {
                this.child(
                    div()
                        .absolute()
                        .left_0()
                        .top_1()
                        .bottom_1()
                        .w(px(MARK_WIDTH))
                        .bg(ruler_color(cx)),
                )
            })
            .when(has_cursor, |this| {
                this.child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left_2()
                        .right_2()
                        .rounded(theme.radius)
                        .border_1()
                        .border_color(theme.ring),
                )
            })
            .into_any_element()
    }
}

/// Returns the mark at a tool that works in the background: a dot for an active tool, and a
/// ring for a running one.
fn activity_mark(tool: &'static str, activity: Activity, cx: &App) -> impl IntoElement + use<> {
    let (name, label, explanation) = match activity {
        Activity::Active => ("active", "Active", "Active until you stop the tool"),
        Activity::Running => ("running", "Running", "Running, without a result yet"),
    };
    let mark = div()
        .id(format!("{name}-{tool}"))
        .test_support()
        .role(Role::Image)
        .aria_label(label)
        .flex_none()
        .size(rems(ACTIVE_SIZE))
        .rounded_full()
        .tooltip(move |window, cx| Tooltip::new(explanation).build(window, cx));
    match activity {
        Activity::Active => mark.bg(tone_color(Tone::Good, cx)),
        Activity::Running => mark.border_2().border_color(cx.theme().muted_foreground),
    }
}

impl Render for Sidebar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.rows(cx).len();
        let theme = cx.theme();
        v_flex()
            .size_full()
            .bg(theme.sidebar)
            .child(
                div().flex_none().p_2().child(
                    Button::new("find-tool")
                        .outline()
                        .small()
                        .w_full()
                        .accessibility_label("Find a tool")
                        .child(
                            h_flex()
                                .w_full()
                                .gap_2()
                                .child(quiet_icon(IconName::Search, cx))
                                .child(caption("Find a tool", cx).text_size(BODY).flex_1())
                                .children(Kbd::binding_for_action(
                                    &FindTool,
                                    Some(WINDOW_CONTEXT),
                                    window,
                                )),
                        )
                        .on_click(dispatch(FindTool)),
                ),
            )
            .child(
                div()
                    .id("tools")
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .track_focus(&self.focus)
                    .tab_stop(true)
                    .key_context(LIST_CONTEXT)
                    .role(Role::List)
                    .aria_label("Tools")
                    .on_action(cx.listener(|this, _: &SelectNext, _, cx| this.step(true, cx)))
                    .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| this.step(false, cx)))
                    .on_action(cx.listener(|this, _: &Expand, _, cx| this.expand(cx)))
                    .on_action(cx.listener(|this, _: &Collapse, _, cx| this.collapse(cx)))
                    .on_action(cx.listener(|this, _: &Confirm, _, cx| {
                        if let Some(cursor) = this.cursor {
                            this.activate(cursor, cx);
                        }
                    }))
                    .child(
                        uniform_list(
                            "rows",
                            count,
                            cx.processor(|this, range: Range<usize>, window, cx| {
                                let rows = this.rows(cx);
                                range
                                    .filter_map(|position| {
                                        let row = rows.get(position)?;
                                        Some(this.render_row(position, row, window, cx))
                                    })
                                    .collect()
                            }),
                        )
                        .track_scroll(&self.scroll)
                        .size_full(),
                    )
                    .child(Scrollbar::vertical(&self.scroll)),
            )
    }
}
