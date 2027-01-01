//! Entries that contain other entries.

mod nodes;

use std::ops::Range;

use gpui_kit::{
    AnyElement, App, ClickEvent, Context, FocusHandle, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Pixels, Render, Role, ScrollStrategy, SharedString,
    StatefulInteractiveElement as _, Styled as _, UniformListScrollHandle, Window,
    base::{TestSupportExt as _, TestTextExt as _},
    component::{ActiveTheme as _, Icon, Sizable as _, button::Button, h_flex, input::Copy},
    div,
    prelude::FluentBuilder as _,
    px, relative, text, uniform_list,
};
use kogu_tool::{Tree, TreeNode, format};
use kogu_ui::{
    assets::IconName,
    theme::{BODY, tone_color, tone_icon},
};

use self::nodes::{Nodes, write};
use super::rows::{ROW_HEIGHT, focusable_rows, page, scale, target, visible_text};
use crate::{
    actions::{copy_button, copy_text, create_text, path_buttons, text_button, use_button},
    section::{Content as _, Header, Host, PartOf, Section},
    view::text_name,
};

/// The distance between the levels.
const INDENT: Pixels = px(16.);
/// Deeper levels have the same distance from the edge. A narrow window would hide them.
const INDENTED_LEVELS: usize = 16;
const TRIANGLE_WIDTH: Pixels = px(20.);
/// The least width for the name of a deep entry.
const LEAST_NAME_WIDTH: Pixels = px(80.);
/// The widest detail, as a part of the width of the row.
const DETAIL_SHARE: f32 = 0.5;
/// The part of the color in the bar of a share. The text stays readable.
const SHARE_OPACITY: f32 = 0.14;

/// Shows the entries with the bars of their shares.
///
/// The component `Tree` opens and closes an entry with each click, so a selection for a copy
/// moves the rows. The component also has no page keys, and needs a copy of all entries.
pub struct TreeSection {
    tree: PartOf<Tree>,
    host: Host,
    nodes: Nodes,
    /// The numbers of the entries whose parents are open.
    rows: Vec<usize>,
    /// The number of the selected entry.
    selected: Option<usize>,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
}

impl Section for TreeSection {
    type Content = Tree;
    const IS_LARGE: bool = true;

    fn new(tree: PartOf<Tree>, host: Host, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let nodes = Nodes::new(&tree.roots, &Nodes::default());
        Self {
            rows: nodes.visible(),
            tree,
            host,
            nodes,
            selected: None,
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
        }
    }

    fn update(&mut self, tree: PartOf<Tree>, _: &mut Window, cx: &mut Context<Self>) {
        let nodes = Nodes::new(&tree.roots, &self.nodes);
        self.selected = self
            .selected
            .and_then(|number| nodes.find(&self.nodes, number));
        self.tree = tree;
        self.nodes = nodes;
        self.show_rows(cx);
    }

    fn header(&self, _: &mut Window, cx: &mut Context<Self>) -> Header {
        let name = text_name(&self.tree.title);
        let copy = copy_button(name).on_click(cx.listener(|this, _, window, cx| {
            let tree = this.tree.clone();
            create_text(move || write(&tree.roots), window, cx, {
                let tree = this.tree.clone();
                move |text, window, cx| {
                    copy_text(&text, text_name(&tree.title), false, window, cx);
                }
            });
        }));
        let use_tree = use_button(name).on_click(cx.listener(|this, _, window, cx| {
            let (tree, host) = (this.tree.clone(), this.host.clone());
            create_text(
                move || write(&tree.roots),
                window,
                cx,
                move |text, _, cx| {
                    host.use_text(text, false, cx);
                },
            );
        }));
        let mut actions = vec![copy.into_any_element(), use_tree.into_any_element()];
        let has_levels = (0..self.nodes.len()).any(|number| self.nodes.has_children(number));
        if has_levels {
            actions.push(self.render_open_all(name, cx).into_any_element());
        }
        Header {
            title: self.tree.title(),
            info: count(self.nodes.len()),
            actions,
        }
    }

    fn content_height(&self, _: &Window, cx: &App) -> Pixels {
        // The border shows the focus.
        ROW_HEIGHT * scale(cx) * self.rows.len().max(1) as f32 + px(2.)
    }
}

fn count(entries: usize) -> SharedString {
    if entries == 1 {
        "1 entry".into()
    } else {
        format!("{} entries", format::number(entries as u64)).into()
    }
}

impl TreeSection {
    fn show_rows(&mut self, cx: &mut Context<Self>) {
        self.rows = self.nodes.visible();
        cx.notify();
    }

    fn set_open(&mut self, number: usize, is_open: bool, cx: &mut Context<Self>) {
        self.nodes.set_open(number, is_open);
        self.show_rows(cx);
        // A closed entry hides the selected entry below.
        if self.selected.is_some() && self.row_of_selection().is_none() {
            self.selected = Some(number);
        }
    }

    fn row_of_selection(&self) -> Option<usize> {
        self.rows.binary_search(&self.selected?).ok()
    }

    fn select(&mut self, number: usize, cx: &mut Context<Self>) {
        self.selected = Some(number);
        if let Some(row) = self.row_of_selection() {
            self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
        }
        cx.notify();
    }

    fn press(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // A button in a row handles its own keys.
        if !self.focus.is_focused(window) {
            return;
        }
        let key = event.keystroke.key.as_str();
        if event.keystroke.modifiers.modified() {
            if key == "c" && event.keystroke.modifiers.platform {
                self.copy_selection(&Copy, window, cx);
            }
            return;
        }
        let row = self.row_of_selection();
        let page = page(&self.scroll, ROW_HEIGHT * scale(cx));
        if let Some(row) = target(key, row, self.rows.len(), page) {
            cx.stop_propagation();
            self.select(self.rows[row], cx);
            return;
        }
        let Some(number) = self.selected else {
            return;
        };
        let is_open = self.nodes.is_open(number);
        match key {
            "right" if is_open => self.select(number + 1, cx),
            "right" if self.nodes.has_children(number) => self.set_open(number, true, cx),
            "left" if is_open => self.set_open(number, false, cx),
            "left" => {
                if let Some(parent) = self.nodes.parent(number) {
                    self.select(parent, cx);
                }
            }
            "enter" | "space" => self.set_open(number, !is_open, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn copy_selection(&mut self, _: &Copy, window: &mut Window, cx: &mut Context<Self>) {
        let node = |number| self.nodes.node(&self.tree.roots, number);
        if let Some(node) = self.selected.and_then(node) {
            copy_text(&node.label, "the name", false, window, cx);
        }
    }

    fn render_open_all(&self, name: &str, cx: &Context<Self>) -> Button {
        let is_all_open = self.nodes.is_all_open();
        let (label, verb) = if is_all_open {
            ("Close all", "Close")
        } else {
            ("Open all", "Open")
        };
        text_button("open-all", label, format!("{verb} all levels of {name}")).on_click(
            cx.listener(move |this, _, _, cx| {
                this.nodes.set_all_open(!is_all_open);
                if this.row_of_selection().is_none() {
                    this.selected = None;
                }
                this.show_rows(cx);
            }),
        )
    }

    fn render_triangle(&self, number: usize, cx: &Context<Self>) -> impl IntoElement + use<> {
        let icon = if self.nodes.is_open(number) {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        div()
            .id("triangle")
            .test_support()
            .flex_none()
            .w(TRIANGLE_WIDTH * scale(cx))
            .when(self.nodes.has_children(number), |this| {
                this.child(
                    Icon::new(icon)
                        .small()
                        .text_color(cx.theme().muted_foreground),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.focus.focus(window, cx);
                    let is_open = this.nodes.is_open(number);
                    this.set_open(number, !is_open, cx);
                }))
            })
    }

    fn render_row(&self, number: usize, cx: &Context<Self>) -> Option<AnyElement> {
        let node: &TreeNode = self.nodes.node(&self.tree.roots, number)?;
        let theme = cx.theme();
        let scale = scale(cx);
        let depth = self.nodes.depth(number);
        let is_selected = self.selected == Some(number);
        let label = SharedString::from(visible_text(&node.label).into_owned());
        let detail = SharedString::from(visible_text(&node.detail).into_owned());
        let color = tone_color(node.tone, cx);
        let spoken = if detail.is_empty() {
            label.clone()
        } else {
            format!("{label}, {detail}").into()
        };
        let share = node.share.filter(|share| *share > 0.).map(|share| {
            div()
                .id("share")
                .absolute()
                // The space separates the bars of two rows.
                .top_px()
                .bottom_px()
                .left_0()
                .w(relative(share.min(1.)))
                .bg(theme.blue.opacity(SHARE_OPACITY))
                .test_support()
        });
        let buttons = node.path.as_deref().map(|path| {
            h_flex()
                .flex_none()
                // A control without opacity still accepts the focus.
                .when(!is_selected, |this| {
                    this.opacity(0.)
                        .group_hover("node", |style| style.opacity(1.))
                })
                .children(path_buttons(path).map(|button| button.xsmall().tab_stop(is_selected)))
        });
        let indent = INDENT * depth.min(INDENTED_LEVELS) as f32;
        let row = h_flex()
            .id(("node", number))
            .test_support()
            .role(Role::TreeItem)
            .aria_label(spoken)
            .aria_level(depth + 1)
            .aria_selected(is_selected)
            .when(self.nodes.has_children(number), |this| {
                let is_open = self.nodes.is_open(number);
                // macOS has no attribute for the state, so the description names it.
                this.aria_expanded(is_open).aria_description(if is_open {
                    "Expanded"
                } else {
                    "Collapsed"
                })
            })
            .when(is_selected, |this| {
                this.aria_active_descendant().bg(theme.list_active)
            })
            .when(!is_selected, |this| {
                this.hover(|style| style.bg(theme.list_hover))
            })
            .group("node")
            .relative()
            .w_full()
            .h(ROW_HEIGHT * scale)
            .pl((px(12.) + indent) * scale)
            .pr_4()
            .text_size(BODY)
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.focus.focus(window, cx);
                this.select(number, cx);
                if event.click_count() == 2 && this.nodes.has_children(number) {
                    let is_open = this.nodes.is_open(number);
                    this.set_open(number, !is_open, cx);
                }
            }))
            .children(share)
            .child(self.render_triangle(number, cx))
            .children(tone_icon(node.tone).map(|icon| {
                Icon::new(icon)
                    .small()
                    .flex_none()
                    .mr_1p5()
                    .text_color(color)
            }))
            .child(
                div()
                    .min_w(LEAST_NAME_WIDTH)
                    .truncate()
                    .text_color(color)
                    .child(label.clone())
                    .test_text(label),
            )
            .child(div().flex_1().min_w_4())
            .children(buttons)
            .when(!detail.is_empty(), |this| {
                this.child(
                    div()
                        .flex_none()
                        .max_w(relative(DETAIL_SHARE))
                        .ml_2()
                        .truncate()
                        .text_color(theme.muted_foreground)
                        .child(detail.clone())
                        .test_text(detail),
                )
            });
        Some(row.into_any_element())
    }
}

impl Render for TreeSection {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.rows.is_empty() {
            let message = "The tree is empty";
            return div()
                .px_4()
                .py_1()
                .text_size(BODY)
                .text_color(cx.theme().muted_foreground)
                .child(text!(message))
                .test_text(message)
                .into_any_element();
        }
        let render = cx.processor(|this, range: Range<usize>, _, cx| {
            let rows = this.rows.get(range).unwrap_or_default();
            rows.iter()
                .filter_map(|number| this.render_row(*number, cx))
                .collect::<Vec<_>>()
        });
        let rows = uniform_list("rows", self.rows.len(), render);
        focusable_rows("tree", rows, &self.scroll, &self.focus, cx)
            .test_support()
            .role(Role::Tree)
            .aria_label(text_name(&self.tree.title).to_owned())
            .on_key_down(cx.listener(Self::press))
            .on_action(cx.listener(Self::copy_selection))
            .into_any_element()
    }
}
