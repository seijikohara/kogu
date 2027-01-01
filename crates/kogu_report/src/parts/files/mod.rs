//! Groups of files that the user can move to the Trash.
//!
//! The section only selects the files. The owner of the view asks the user, checks the
//! files again, and moves them.

mod list;

use std::{ops::Range, path::Path, sync::LazyLock};

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, FocusHandle, FontWeight, InteractiveElement as _,
    IntoElement, KeyDownEvent, ParentElement as _, Pixels, Render, Role, ScrollStrategy,
    SharedString, StatefulInteractiveElement as _, Styled as _, Task, UniformListScrollHandle,
    Window,
    base::{TestSupportExt as _, TestTextExt as _},
    component::{
        ActiveTheme as _, Disableable as _, Icon, Sizable as _, button::Button, checkbox::Checkbox,
        h_flex, input::Copy, v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px, text, uniform_list,
};
use kogu_tool::{Files, Tone, format};
use kogu_ui::{
    assets::IconName,
    elements::{Described as _, button_caption, strip},
    theme::{BODY, tone_color},
};

use self::list::{List, Row, measure};
use super::rows::{ROW_HEIGHT, focusable_rows, page, scale, target, visible_text};
use crate::{
    ReportEvent,
    actions::{copy_button, copy_text, create_text, path_buttons, text_button, use_button},
    section::{Content as _, Header, Host, PartOf, Section},
    view::text_name,
};

/// The height of the row with the commands.
const BAR_HEIGHT: Pixels = px(44.);
/// The height of the text in the warning about a complete group.
const WARNING_LINE: Pixels = px(20.);
/// The space above and below the text of the warning, and its line.
const WARNING_EDGES: Pixels = px(17.);
/// The lines between the areas, and the lines that show the focus.
const LINES: Pixels = px(4.);
/// The folder of the user has a short name in a path.
static HOME: LazyLock<Option<std::path::PathBuf>> = LazyLock::new(std::env::home_dir);

/// Returns the height of the warning about a complete group.
fn warning_height(cx: &App) -> Pixels {
    WARNING_LINE * scale(cx) + WARNING_EDGES
}

/// Shows the groups in rows of different types.
///
/// The arrow keys of the component `List` replace the selection. The selected files here stay
/// selected while the user reads the other rows.
pub struct FilesSection {
    files: PartOf<Files>,
    host: Host,
    list: List,
    /// The size of each file. The list is empty until the background task ends.
    sizes: Vec<Option<u64>>,
    /// The file that the keys use.
    current: Option<usize>,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
    _measurement: Task<()>,
}

impl Section for FilesSection {
    type Content = Files;
    const IS_LARGE: bool = true;

    fn new(files: PartOf<Files>, host: Host, _: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            list: List::new(&files, None),
            _measurement: Self::measure(&files, cx),
            files,
            host,
            sizes: Vec::new(),
            current: None,
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
        }
    }

    fn update(&mut self, files: PartOf<Files>, _: &mut Window, cx: &mut Context<Self>) {
        let list = List::new(&files, Some((&self.files, &self.list)));
        let current = self
            .current
            .and_then(|file| self.list.entry(&self.files, file));
        self.current = current.and_then(|entry| list.find(&files, &entry.path));
        self._measurement = Self::measure(&files, cx);
        self.sizes.clear();
        self.list = list;
        self.files = files;
        cx.notify();
    }

    fn header(&self, _: &mut Window, cx: &mut Context<Self>) -> Header {
        let name = text_name(&self.files.title);
        let copy = copy_button(name).on_click(cx.listener(|this, _, window, cx| {
            let files = this.files.clone();
            create_text(
                move || paths(&files),
                window,
                cx,
                |text, window, cx| {
                    copy_text(&text, "the paths", false, window, cx);
                },
            );
        }));
        let use_paths = use_button(name).on_click(cx.listener(|this, _, window, cx| {
            let (files, host) = (this.files.clone(), this.host.clone());
            create_text(
                move || paths(&files),
                window,
                cx,
                move |text, _, cx| {
                    host.use_text(text, false, cx);
                },
            );
        }));
        let files = format::count(self.list.len(), "file");
        let groups = format::count(self.files.groups.len(), "group");
        Header {
            title: self.files.title(),
            info: format!("{files} in {groups}").into(),
            actions: vec![copy.into_any_element(), use_paths.into_any_element()],
        }
    }

    fn content_height(&self, _: &Window, cx: &App) -> Pixels {
        let rows = ROW_HEIGHT * self.list.rows().len().max(1) as f32;
        let warning = if self.complete_groups() > 0 {
            warning_height(cx)
        } else {
            px(0.)
        };
        (rows + BAR_HEIGHT) * scale(cx) + warning + LINES
    }
}

/// Writes one path in each line.
fn paths(files: &Files) -> String {
    let entries = files.groups.iter().flat_map(|group| &group.files);
    let lines: Vec<_> = entries.map(|entry| entry.path.to_string_lossy()).collect();
    lines.join("\n")
}

/// Returns the path of the folder. `~` replaces the folder of the user.
fn folder(path: &Path) -> SharedString {
    let folder = path.parent().unwrap_or(path);
    let short = HOME
        .as_ref()
        .and_then(|home| folder.strip_prefix(home).ok())
        .map(|rest| Path::new("~").join(rest));
    let folder = short.as_deref().unwrap_or(folder).to_string_lossy();
    folder.into_owned().into()
}

impl FilesSection {
    /// Reads the sizes in the background. A disk in the network can be slow.
    fn measure(files: &PartOf<Files>, cx: &Context<Self>) -> Task<()> {
        let files = files.clone();
        let sizes = cx.background_spawn(async move { measure(&files) });
        cx.spawn(async move |this, cx| {
            let sizes = sizes.await;
            // The update fails only without the section.
            let _ = this.update(cx, |this, cx| {
                this.sizes = sizes;
                cx.notify();
            });
        })
    }

    /// Returns the number of groups with only selected files.
    fn complete_groups(&self) -> usize {
        let counts = self.list.counts(&self.files);
        let groups = self.files.groups.iter().zip(counts);
        let is_complete = |(group, count): &(&kogu_tool::FileGroup, usize)| {
            *count > 0 && *count == group.files.len()
        };
        groups.filter(is_complete).count()
    }

    fn toggle(&mut self, file: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        self.current = Some(file);
        self.list.toggle(file);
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
                self.copy_path(&Copy, window, cx);
            }
            return;
        }
        let page = page(&self.scroll, ROW_HEIGHT * scale(cx));
        if let Some(file) = target(key, self.current, self.list.len(), page) {
            self.current = Some(file);
            // The title of the group is above its first file.
            let row = if file == 0 { 0 } else { self.list.row(file) };
            self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
            cx.notify();
        } else if let ("space" | "enter", Some(file)) = (key, self.current) {
            self.toggle(file, window, cx);
        } else {
            return;
        }
        cx.stop_propagation();
    }

    fn copy_path(&mut self, _: &Copy, window: &mut Window, cx: &mut Context<Self>) {
        let entry = |file| self.list.entry(&self.files, file);
        if let Some(entry) = self.current.and_then(entry) {
            copy_text(&entry.path.to_string_lossy(), "the path", false, window, cx);
        }
    }

    fn render_bar(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let count = self.list.selection().count();
        let [selected, all] = [count, self.list.len()].map(|count| format::number(count as u64));
        let mut summary = format!("{selected} of {all} selected");
        let size = self.list.size(&self.sizes).text();
        if let Some(size) = size.filter(|_| count > 0) {
            summary.push_str(", ");
            summary.push_str(&size);
        }
        let summary = SharedString::from(summary);
        let trash = Button::new("trash")
            .outline()
            .small()
            .icon(IconName::Trash)
            .label("Move to Trash…")
            .disabled(count == 0)
            .on_click(cx.listener(|this, _, _, cx| {
                let entry = |file| this.list.entry(&this.files, file);
                let entries = this.list.selection().filter_map(entry);
                let paths = entries.map(|entry| entry.path.clone()).collect();
                this.host.emit(ReportEvent::Trash(paths), cx);
            }));
        h_flex()
            .flex_none()
            .h(BAR_HEIGHT * scale(cx))
            .gap_1()
            .pl_4()
            .pr_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .text_size(BODY)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .child(text!(summary.clone()))
                    .test_text(summary),
            )
            .child(div().flex_1())
            .when(count > 0, |this| {
                let button = text_button("select-none", "Select none", "Select none");
                this.child(button.on_click(cx.listener(|this, _, _, cx| {
                    this.list.select_none();
                    cx.notify();
                })))
            })
            .when(self.list.has_other_suggestion(&self.files), |this| {
                let explanation = "Select the files that the tool suggests";
                let label = "Select suggested";
                let button = text_button("select-suggested", label, label)
                    .accessibility_description(explanation);
                this.child(button.on_click(cx.listener(|this, _, _, cx| {
                    this.list.select_suggested(&this.files);
                    cx.notify();
                })))
            })
            .child(trash)
    }

    fn render_warning(&self, cx: &App) -> Option<AnyElement> {
        let groups = self.complete_groups();
        let end = match groups {
            0 => return None,
            1 => "The group keeps no file.",
            _ => "The groups keep no file.",
        };
        let groups = format::count(groups, "group");
        let text = format!("All files of {groups} are selected. {end}");
        // A narrow list cuts the text, because the height of the area is constant.
        let warning = strip("warning", Tone::Caution, text)
            .h(warning_height(cx))
            .whitespace_nowrap()
            .text_ellipsis();
        Some(warning.into_any_element())
    }

    fn render_group(&self, number: usize, count: usize, cx: &App) -> Option<AnyElement> {
        let group = self.files.groups.get(number)?;
        let theme = cx.theme();
        let title = SharedString::from(visible_text(&group.title).into_owned());
        let detail = SharedString::from(visible_text(&group.detail).into_owned());
        let is_complete = count > 0 && count == group.files.len();
        let state = SharedString::from(match count {
            0 => String::new(),
            _ if is_complete => "All selected".to_owned(),
            _ => format!("{} selected", format::number(count as u64)),
        });
        let caution = tone_color(Tone::Caution, cx);
        let row = h_flex()
            .id(("group", number))
            .test_support()
            .role(Role::Heading)
            .aria_label(format!("{title}, {detail}, {state}"))
            .w_full()
            .h(ROW_HEIGHT * scale(cx))
            .gap_2()
            .px_4()
            .bg(theme.muted)
            .text_size(BODY)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title.clone())
                    .test_text(title),
            )
            .child(
                button_caption(detail.clone(), cx)
                    .flex_none()
                    .test_text(detail),
            )
            .child(div().flex_1())
            .when(is_complete, |this| {
                let icon = Icon::new(IconName::TriangleAlert).small();
                this.child(icon.text_color(caution))
            })
            .child(
                button_caption(state.clone(), cx)
                    .flex_none()
                    .test_text(state),
            );
        Some(row.into_any_element())
    }

    fn render_file(&self, file: usize, cx: &Context<Self>) -> Option<AnyElement> {
        let entry = self.list.entry(&self.files, file)?;
        let theme = cx.theme();
        let is_current = self.current == Some(file);
        let is_selected = self.list.is_selected(file);
        let name = SharedString::from(format::file_name(&entry.path));
        let folder = folder(&entry.path);
        let detail = SharedString::from(visible_text(&entry.detail).into_owned());
        let buttons = h_flex()
            .flex_none()
            // A control without opacity still accepts the focus.
            .when(!is_current, |this| {
                this.opacity(0.)
                    .group_hover("file", |style| style.opacity(1.))
            })
            .children(path_buttons(&entry.path).map(|button| button.xsmall().tab_stop(is_current)));
        let row = h_flex()
            .id(("file", file))
            .test_support()
            .role(Role::ListItem)
            .aria_label(format!("{name}, {folder}, {detail}"))
            .aria_selected(is_selected)
            .when(is_current, |this| {
                this.aria_active_descendant().bg(theme.list_active)
            })
            .when(!is_current, |this| {
                this.hover(|style| style.bg(theme.list_hover))
            })
            .group("file")
            .w_full()
            .h(ROW_HEIGHT * scale(cx))
            .gap_2()
            .px_4()
            .text_size(BODY)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.focus.focus(window, cx);
                this.current = Some(file);
                cx.notify();
            }))
            .child(
                Checkbox::new("select")
                    .small()
                    .checked(is_selected)
                    .accessibility_label(format!("Select {name}"))
                    // The list has one stop, and the space key selects the current file.
                    .tab_stop(false)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.toggle(file, window, cx);
                    })),
            )
            .child(
                div()
                    .id("name")
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(name.clone())
                    .test_text(name),
            )
            .child(
                // The end of the path differs between the files.
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis_start()
                    .text_color(theme.muted_foreground)
                    .child(folder.clone())
                    .test_text(folder),
            )
            .child(
                button_caption(detail.clone(), cx)
                    .flex_none()
                    .max_w(gpui_kit::relative(0.4))
                    .truncate()
                    .test_text(detail),
            )
            .child(buttons);
        Some(row.into_any_element())
    }
}

impl Render for FilesSection {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.list.rows().is_empty() {
            let message = "There are no files";
            return div()
                .px_4()
                .py_1()
                .text_size(BODY)
                .text_color(cx.theme().muted_foreground)
                .child(text!(message))
                .test_text(message)
                .into_any_element();
        }
        let counts = self.list.counts(&self.files);
        let render = cx.processor(move |this, range: Range<usize>, _, cx| {
            let rows = this.list.rows().get(range).unwrap_or_default();
            let render = |row: &Row| match *row {
                Row::Group(group) => this.render_group(group, counts[group], cx),
                Row::File(file) => this.render_file(file, cx),
            };
            rows.iter().filter_map(render).collect::<Vec<_>>()
        });
        let rows = uniform_list("rows", self.list.rows().len(), render);
        let rows = focusable_rows("files", rows, &self.scroll, &self.focus, cx)
            .test_support()
            .role(Role::List)
            .aria_label(text_name(&self.files.title).to_owned())
            .on_key_down(cx.listener(Self::press))
            .on_action(cx.listener(Self::copy_path));
        v_flex()
            .size_full()
            .child(self.render_bar(cx))
            .children(self.render_warning(cx))
            .child(div().flex_1().min_h_0().child(rows))
            .into_any_element()
    }
}
