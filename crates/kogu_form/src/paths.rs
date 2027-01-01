//! The lists of files and folders.

use std::path::Path;

use gpui_kit::{
    AnyElement, App, Context, ExternalPaths, FocusHandle, InteractiveElement as _,
    IntoElement as _, KeyDownEvent, Modifiers, ParentElement as _, Rems, Role, ScrollStrategy,
    StatefulInteractiveElement as _, Styled as _, UniformListScrollHandle, Window,
    base::TestSupportExt as _,
    component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, input::Paste},
    div,
    prelude::FluentBuilder as _,
    rems, uniform_list,
};
use kogu_tool::{Field, Value, Wants, format};
use kogu_ui::{
    assets::IconName,
    elements::{button_caption, caption, icon_button, quiet_icon},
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
/// The name of an image without a file.
const PICTURE: &str = "Pasted image";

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

/// The parts of a row.
struct Entry {
    icon: IconName,
    name: String,
    /// The folder of a file. An image has none.
    folder: String,
    /// The size, or the reason why the app has none.
    size: String,
    /// The name for VoiceOver.
    label: String,
}

impl Entry {
    fn of_path(path: &Path, facts: &Facts) -> Self {
        let folder = path.parent().unwrap_or_else(|| Path::new(""));
        let size = facts.text();
        let path_text = path.display();
        let label = if size.is_empty() {
            path_text.to_string()
        } else {
            format!("{path_text}, {size}")
        };
        Self {
            icon: facts.icon(),
            name: format::file_name(path),
            folder: folder.display().to_string(),
            size,
            label,
        }
    }

    fn of_picture(content: &[u8]) -> Self {
        let size = format::bytes(content.len() as u64);
        Self {
            icon: IconName::Image,
            name: PICTURE.to_owned(),
            folder: String::new(),
            label: format!("{PICTURE}, {size}"),
            size,
        }
    }
}

/// Returns the text in an empty list.
fn invitation(wants: Wants, or_picture: bool) -> String {
    let text = match wants {
        Wants::File => "Drop a file here",
        Wants::Files => "Drop files here",
        Wants::Folder => "Drop a folder here",
        Wants::Folders => "Drop folders here",
        Wants::Any => "Drop files and folders here",
    };
    if or_picture {
        format!("{text}, or paste an image")
    } else {
        text.to_owned()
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

    /// Returns the number of rows. An image and files are never in the same list.
    fn count(&self, id: &str) -> usize {
        match self.input.picture(id) {
            Some(_) => 1,
            None => self.input.paths(id).len(),
        }
    }

    fn remove_path(&mut self, id: &'static str, index: usize, cx: &mut Context<Self>) {
        if self.input.picture(id).is_some() {
            if let Some(control) = self.paths_control(id) {
                control.selected = None;
            }
            self.change(id, Value::Paths(Vec::new()), cx);
            return;
        }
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
        let Some(last) = self.count(id).checked_sub(1) else {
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

    /// Shows the files and the folders of a field.
    ///
    /// The component `List` consumes ⌘↩ while no row has the selection. The key runs the tool.
    pub(crate) fn render_paths(
        &self,
        field: &Field,
        (wants, or_picture): (Wants, bool),
        control: &PathsControl,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = field.id;
        let count = self.count(id);
        let choose = command(part(id, "choose"), "Choose…")
            .on_click(cx.listener(move |form, _, window, cx| form.choose(id, window, cx)));
        let clear = command(part(id, "clear"), "Clear")
            .disabled(count == 0)
            .on_click(cx.listener(move |form, _, _, cx| {
                form.change(id, Value::Paths(Vec::new()), cx);
            }));
        let paste = or_picture.then(|| {
            command(part(id, "paste"), "Paste").on_click(cx.listener(move |form, _, window, cx| {
                form.paste_files(id, true, window, cx);
            }))
        });
        let is_list = takes_many(wants);
        let info = (is_list && count > 0).then(|| format::count(count, "item"));
        let ring = cx.theme().ring;
        let content = if count == 0 {
            let text = if field.hint.is_empty() {
                invitation(wants, or_picture)
            } else {
                field.hint.to_owned()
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
            // The key has no binding in the list. The command of the menu sends the action.
            .on_action(cx.listener(move |form, _: &Paste, window, cx| {
                form.paste_files(id, or_picture, window, cx);
            }))
            .on_key_down(cx.listener(move |form, event: &KeyDownEvent, window, cx| {
                let key = &event.keystroke;
                if key.key == "v" && key.modifiers == Modifiers::command() {
                    cx.stop_propagation();
                    form.paste_files(id, or_picture, window, cx);
                }
            }))
            .child(
                heading(field.label)
                    .child(choose)
                    .children(paste)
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
        let count = self.count(id);
        let entry = if let Some(content) = self.input.picture(id) {
            Entry::of_picture(content)
        } else {
            let path = self.input.paths(id).get(index)?;
            Entry::of_path(path, self.facts.get(path).unwrap_or(&Facts::Unknown))
        };
        let Entry {
            icon,
            name,
            folder,
            size,
            label,
        } = entry;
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
            .aria_label(label)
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
            .child(quiet_icon(icon, cx).flex_none())
            .child(div().flex_none().max_w_1_2().truncate().child(name))
            .child(button_caption(folder, cx).flex_1().min_w_0().truncate())
            .child(button_caption(size, cx).flex_none())
            .child(remove);
        Some(row.into_any_element())
    }
}
