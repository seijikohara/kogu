//! The lists of files and folders.

use std::path::Path;

use gpui_kit::{
    AnyElement, App, Context, ExternalPaths, FocusHandle, InteractiveElement as _,
    IntoElement as _, KeyDownEvent, ParentElement as _, Rems, Role, ScrollStrategy,
    StatefulInteractiveElement as _, Styled as _, UniformListScrollHandle, Window,
    base::TestSupportExt as _,
    component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex},
    div,
    prelude::FluentBuilder as _,
    rems, uniform_list,
};
use kogu_tool::{Field, Value, Wants, format};
use kogu_ui::{
    assets::IconName,
    elements::{caption, icon_button, quiet_icon},
    theme::BODY,
};

use crate::{
    Form,
    control::Control,
    files::{Facts, takes_many},
    form::part,
    frame::{command, drop_target, extent, heading, large_field},
};

/// The height of a row. All rows have the same height, so the list draws only the visible
/// ones.
const ROW: Rems = rems(1.75);

pub(crate) struct PathsControl {
    focus: FocusHandle,
    selected: Option<usize>,
    scroll: UniformListScrollHandle,
}

impl PathsControl {
    pub fn new(cx: &App) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            selected: None,
            scroll: UniformListScrollHandle::new(),
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.focus.focus(window, cx);
    }

    fn select(&mut self, index: usize) {
        self.selected = Some(index);
        self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
    }
}

/// Returns the text in an empty list.
fn invitation(wants: Wants) -> &'static str {
    match wants {
        Wants::File => "Drop a file here",
        Wants::Files => "Drop files here",
        Wants::Folder => "Drop a folder here",
        Wants::Folders => "Drop folders here",
        Wants::Any => "Drop files and folders here",
    }
}

impl Form {
    fn paths_control(&mut self, id: &str) -> Option<&mut PathsControl> {
        let index = self.position(id)?;
        match &mut self.controls[index] {
            Control::Paths(control) => Some(control),
            _ => None,
        }
    }

    fn remove_path(&mut self, id: &'static str, index: usize, cx: &mut Context<Self>) {
        let mut paths = self.input.paths(id).to_vec();
        if index >= paths.len() {
            return;
        }
        paths.remove(index);
        let last = paths.len().checked_sub(1);
        if let Some(control) = self.paths_control(id) {
            // The next path takes the position of the removed one.
            control.selected = control.selected.and_then(|index| Some(index.min(last?)));
        }
        self.change(id, Value::Paths(paths), cx);
    }

    /// Selects and removes paths with the keyboard.
    fn press_in_paths(&mut self, id: &'static str, key: &str, cx: &mut Context<Self>) -> bool {
        let Some(last) = self.input.paths(id).len().checked_sub(1) else {
            return false;
        };
        let Some(control) = self.paths_control(id) else {
            return false;
        };
        // The page can show a shorter list than before.
        let selected = control.selected.map(|index| index.min(last));
        match (key, selected) {
            ("down", None) | ("home", _) => control.select(0),
            ("down", Some(index)) => control.select(last.min(index + 1)),
            ("up", None) | ("end", _) => control.select(last),
            ("up", Some(index)) => control.select(index.saturating_sub(1)),
            ("backspace" | "delete", Some(index)) => self.remove_path(id, index, cx),
            _ => return false,
        }
        cx.notify();
        true
    }

    pub(crate) fn render_paths(
        &self,
        field: &Field,
        wants: Wants,
        control: &PathsControl,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = field.id;
        let count = self.input.paths(id).len();
        let choose = command(part(id, "choose"), "Choose…")
            .on_click(cx.listener(move |form, _, window, cx| form.choose(id, window, cx)));
        let clear = command(part(id, "clear"), "Clear")
            .disabled(count == 0)
            .on_click(cx.listener(move |form, _, _, cx| {
                form.change(id, Value::Paths(Vec::new()), cx);
            }));
        let is_list = takes_many(wants);
        let info = (is_list && count > 0).then(|| format::count(count, "item"));
        let ring = cx.theme().ring;
        let content = if count == 0 {
            let text = if field.hint.is_empty() {
                invitation(wants)
            } else {
                field.hint
            };
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .p_2()
                .child(caption(text, cx))
                .into_any_element()
        } else {
            let rows = cx.processor(
                move |form: &mut Self, range: std::ops::Range<usize>, _, cx| {
                    range
                        .filter_map(|index| form.render_path(id, index, cx))
                        .collect::<Vec<_>>()
                },
            );
            uniform_list(part(id, "list"), count, rows)
                .track_scroll(&control.scroll)
                .flex_1()
                .into_any_element()
        };
        let list = div()
            .id(part(id, "paths"))
            .track_focus(&control.focus)
            .role(Role::ListBox)
            .aria_label(field.label)
            .on_key_down(cx.listener(move |form, event: &KeyDownEvent, _, cx| {
                let key = &event.keystroke;
                if !key.modifiers.modified() && form.press_in_paths(id, &key.key, cx) {
                    cx.stop_propagation();
                }
            }))
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().input)
            .focus(|style| style.border_color(ring))
            .child(content);
        large_field(id)
            .on_drop(cx.listener(move |form, paths: &ExternalPaths, window, cx| {
                form.receive(id, paths.paths().to_vec(), window, cx);
            }))
            .child(
                heading(field.label)
                    .child(choose)
                    .child(clear)
                    .children(info.map(|info| extent(id, info, cx))),
            )
            .child(list)
            .children(self.render_notes(field, cx))
            .child(drop_target(id, cx))
            .into_any_element()
    }

    fn render_path(
        &mut self,
        id: &'static str,
        index: usize,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let is_selected = self.paths_control(id)?.selected == Some(index);
        let count = self.input.paths(id).len();
        let path = self.input.paths(id).get(index)?;
        let facts = self.facts.get(path).unwrap_or(&Facts::Unknown);
        let name = format::file_name(path);
        let folder = path.parent().unwrap_or_else(|| Path::new(""));
        let remove = icon_button(
            part(id, &format!("remove-{index}")),
            IconName::X,
            format!("Remove {name}"),
        )
        .xsmall()
        // The list removes a path with the Delete key.
        .tab_stop(false)
        .on_click(cx.listener(move |form, _, _, cx| {
            cx.stop_propagation();
            form.remove_path(id, index, cx);
        }));
        let theme = cx.theme();
        let row = h_flex()
            .id(part(id, &format!("path-{index}")))
            .test_support()
            .role(Role::ListBoxOption)
            .aria_label(path.display().to_string())
            .aria_selected(is_selected)
            .aria_position_in_set(index + 1)
            .aria_size_of_set(count)
            .w_full()
            .h(ROW)
            .px_2()
            .gap_2()
            .text_size(BODY)
            .map(|this| {
                if is_selected {
                    this.bg(theme.list_active)
                } else {
                    this.hover(|style| style.bg(theme.list_hover))
                }
            })
            .on_click(cx.listener(move |form, _, window, cx| {
                if let Some(control) = form.paths_control(id) {
                    control.selected = Some(index);
                    control.focus.focus(window, cx);
                    cx.notify();
                }
            }))
            .child(quiet_icon(facts.icon(), cx).flex_none())
            .child(div().flex_none().max_w_1_2().truncate().child(name))
            .child(
                caption(folder.display().to_string(), cx)
                    .flex_1()
                    .min_w_0()
                    .truncate(),
            )
            .child(caption(facts.text(), cx).flex_none())
            .child(remove);
        Some(row.into_any_element())
    }
}
