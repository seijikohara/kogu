//! The list with the favorites and all tools.

use std::{
    cell::RefCell,
    collections::{BTreeMap, HashSet},
    rc::Rc,
    sync::Arc,
};

use gpui_kit::{
    App, Bounds, ClickEvent, Context, ElementId, EventEmitter, FocusHandle,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window,
    base::{ElementExt as _, TestSupportExt as _},
    component::{
        ActiveTheme as _, Collapsible, Icon, Sizable as _,
        button::Button,
        h_flex,
        kbd::Kbd,
        sidebar::{
            Sidebar as SidebarView, SidebarGroup, SidebarItem, SidebarMenu, SidebarMenuItem,
        },
        tooltip::Tooltip,
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    rems, transparent_black,
};
use kogu_tool::{Group, Tone, Tool};
use kogu_ui::{
    assets::IconName,
    elements::{Described as _, button_caption, quiet_icon},
    theme::{BODY, CAPTION, tone_color},
};

use crate::{
    actions::{FindTool, WINDOW_CONTEXT, dispatch, key_text},
    catalog::{Catalog, icon_of},
    settings::Settings,
};

/// The height of a row grows with the text.
const ROW_HEIGHT: f32 = 1.75;
/// The size of the mark at a tool that works in the background.
const ACTIVE_SIZE: f32 = 0.5;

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
enum Section {
    Favorites,
    Tools(Group),
}

/// Identifies the row of a tool. A favorite tool has two rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Key {
    section: Section,
    tool: &'static str,
}

/// The sections without visible tools in the last drawing.
///
/// The component keeps the state of a section, but forgets it with the identity of the menu.
type Closed = Rc<RefCell<HashSet<Section>>>;

pub struct Sidebar {
    catalog: Catalog,
    /// The place before the menu in the order of the Tab key.
    before_menu: FocusHandle,
    /// The row that the user selected last.
    chosen: Option<Key>,
    /// The row of the open tool.
    shown: Option<Key>,
    /// Counts the changes of the open tool from other parts of the window.
    visits: usize,
    closed: Closed,
    /// Whether the next drawing scrolls to the open tool.
    wants_reveal: bool,
    /// Whether the menu gets the focus after the next drawing.
    wants_focus: bool,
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
        cx.observe_global::<Settings>(|this, cx| {
            // The list forgets its position while the window does not show it.
            this.wants_reveal |= Settings::get(cx).hides_sidebar;
            cx.notify();
        })
        .detach();
        Self {
            catalog,
            before_menu: cx.focus_handle(),
            chosen: None,
            shown: None,
            visits: 0,
            closed: Closed::default(),
            wants_reveal: false,
            wants_focus: false,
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
        // A favorite keeps the mark if the user opened it from the favorites.
        let chosen = self.chosen.take().filter(|key| Some(key.tool) == tool);
        if chosen.is_none() {
            self.visits += 1;
            self.wants_reveal = true;
        }
        self.shown = chosen.or_else(|| {
            let info = self.catalog.find(tool?)?.info();
            Some(Key {
                section: Section::Tools(info.group),
                tool: info.id,
            })
        });
        cx.notify();
    }

    /// Moves the keyboard focus to the list.
    pub fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A hidden sidebar needs a drawing first.
        self.wants_focus = !self.before_menu.is_rendered(window);
        if self.wants_focus {
            cx.notify();
        } else {
            // The menu gives no access to its focus. Its row is the next one for the Tab key.
            self.before_menu.focus(window, cx);
            window.focus_next(cx);
        }
    }

    fn open(&mut self, key: Key, cx: &mut Context<Self>) {
        self.chosen = Some(key);
        cx.emit(SidebarEvent::Open(key.tool));
    }

    /// Returns the sections with at least one tool.
    fn sections(&self, cx: &App) -> Vec<(Section, Vec<Arc<dyn Tool>>)> {
        let favorites: Vec<_> = Settings::get(cx)
            .favorites
            .iter()
            .filter_map(|id| self.catalog.find(id).cloned())
            .collect();
        let groups = Group::ALL.map(|group| {
            let tools = self.catalog.of_group(group).cloned().collect();
            (Section::Tools(group), tools)
        });
        std::iter::once((Section::Favorites, favorites))
            .chain(groups)
            .filter(|(_, tools)| !tools.is_empty())
            .collect()
    }

    fn render_section(
        &self,
        section: Section,
        tools: &[Arc<dyn Tool>],
        wants_reveal: bool,
        cx: &mut Context<Self>,
    ) -> SidebarMenuItem {
        let label = section.label();
        let tools: Vec<_> = tools
            .iter()
            .map(|tool| self.render_tool(section, tool, wants_reveal, cx))
            .collect();
        let quiet = cx.theme().muted_foreground;
        let is_open = !self.closed.borrow().contains(&section);
        // VoiceOver on macOS does not receive the state from the component.
        let state = if is_open { "expanded" } else { "collapsed" };
        SidebarMenuItem::new(label)
            .id(label)
            .accessibility_label(format!("{label}, {state}"))
            .default_open(is_open)
            .click_to_toggle(true)
            .text_size(CAPTION)
            .text_color(quiet)
            .border_1()
            .border_color(transparent_black())
            .children(tools)
    }

    fn render_tool(
        &self,
        section: Section,
        tool: &Arc<dyn Tool>,
        wants_reveal: bool,
        cx: &mut Context<Self>,
    ) -> SidebarMenuItem {
        let info = tool.info();
        let key = Key {
            section,
            tool: info.id,
        };
        let is_shown = self.shown == Some(key);
        let icon = Icon::new(icon_of(info)).small();
        let icon = if is_shown {
            icon
        } else {
            icon.text_color(cx.theme().muted_foreground)
        };
        let activity = self.active.get(info.id).copied();
        let label = match activity {
            Some(Activity::Active) => format!("{}, active", info.name),
            Some(Activity::Running) => format!("{}, running", info.name),
            None => info.name.to_owned(),
        };
        let closed = self.closed.clone();
        SidebarMenuItem::new(info.name)
            .id(info.id)
            .icon(icon)
            .accessibility_label(label)
            .active(is_shown)
            .text_size(BODY)
            // The menu cuts the ring of the focus. It also colors the border.
            .border_1()
            .border_color(transparent_black())
            .suffix(move |_, cx| {
                // The menu draws the suffix only for a tool in an open section.
                closed.borrow_mut().remove(&section);
                div()
                    .children(activity.map(|activity| activity_mark(info.id, activity, cx)))
                    .when(is_shown && wants_reveal, |this| {
                        this.on_prepaint(|bounds, window, _| {
                            window.request_autoscroll(row_around(bounds, window));
                        })
                    })
            })
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.open(key, cx)))
    }
}

/// Returns the bounds of the row around its suffix.
fn row_around(suffix: Bounds<Pixels>, window: &Window) -> Bounds<Pixels> {
    let height = rems(ROW_HEIGHT).to_pixels(window.rem_size());
    let mut row = suffix;
    row.origin.y = suffix.center().y - height / 2.;
    row.size.height = height;
    row
}

/// The menu with the tools, and with an own identity after each visit.
///
/// The menu remembers the last row with the focus. After the user opened another tool from
/// another part of the window, the Return key would open the tool of the remembered row.
#[derive(Clone)]
struct Tools {
    menu: SidebarMenu,
    visits: usize,
    sections: Vec<Section>,
    closed: Closed,
}

impl Collapsible for Tools {
    fn is_collapsed(&self) -> bool {
        self.menu.is_collapsed()
    }

    fn collapsed(mut self, collapsed: bool) -> Self {
        self.menu = self.menu.collapsed(collapsed);
        self
    }
}

impl SidebarItem for Tools {
    fn render(
        self,
        id: impl Into<ElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> impl IntoElement {
        // The rows of the open sections remove their section during the drawing.
        self.closed.replace(self.sections.into_iter().collect());
        let visit = SharedString::from(self.visits.to_string());
        self.menu.render(
            ElementId::NamedChild(Arc::new(id.into()), visit),
            window,
            cx,
        )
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
        .rounded(cx.theme().radius_full())
        .tooltip(move |window, cx| Tooltip::new(explanation).build(window, cx));
    match activity {
        Activity::Active => mark.bg(tone_color(Tone::Good, cx)),
        Activity::Running => mark.border_2().border_color(cx.theme().muted_foreground),
    }
}

impl Render for Sidebar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sections = self.sections(cx);
        let this = cx.weak_entity();
        let (closed, named) = (self.closed.clone(), self.closed.borrow().clone());
        let wants_reveal = std::mem::take(&mut self.wants_reveal);
        if std::mem::take(&mut self.wants_focus) {
            cx.defer_in(window, Self::focus);
        }
        let items: Vec<_> = sections
            .iter()
            .map(|(section, tools)| self.render_section(*section, tools, wants_reveal, cx))
            .collect();
        let tools = Tools {
            menu: SidebarMenu::new().gap_1().children(items),
            visits: self.visits,
            sections: sections.into_iter().map(|(section, _)| section).collect(),
            closed: self.closed.clone(),
        };
        let find = "Find a tool";
        let keys = key_text(&FindTool, WINDOW_CONTEXT, window);
        v_flex()
            .size_full()
            .bg(cx.theme().sidebar)
            .child(
                div().flex_none().p_2().child(
                    Button::new("find-tool")
                        .outline()
                        .small()
                        .w_full()
                        .accessibility_label(find)
                        .when_some(keys.clone(), Button::accessibility_description)
                        .child(
                            h_flex()
                                .w_full()
                                .gap_2()
                                .child(quiet_icon(IconName::Search, cx))
                                .child(button_caption(find, cx).text_size(BODY).flex_1())
                                .children(keys.map(Kbd::label)),
                        )
                        .on_click(dispatch(FindTool)),
                ),
            )
            .child(div().track_focus(&self.before_menu))
            .child(
                SidebarView::new("tools")
                    .collapsible(false)
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .border_0()
                    .child(SidebarGroup::new("Tools").child(tools)),
            )
            // Only the drawing shows which sections the user closed. The names of the sections
            // then need another drawing.
            .on_prepaint(move |_, window, cx| {
                if *closed.borrow() != named {
                    // The window can be closed.
                    let _ = this.update(cx, |_, cx| {
                        cx.on_next_frame(window, |_, _, cx| cx.notify());
                    });
                }
            })
    }
}
