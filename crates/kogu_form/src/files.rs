//! Files and folders from a panel and from the Finder.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui_kit::{
    AnyElement, AppContext as _, ClipboardEntry, Context, FocusHandle, InteractiveElement as _,
    IntoElement as _, KeyDownEvent, ParentElement as _, PathPromptOptions, Role,
    StatefulInteractiveElement as _, Styled as _, Window,
    base::TestSupportExt as _,
    component::{ActiveTheme as _, Sizable as _, StyledExt as _, button::Button, h_flex, v_flex},
    div,
};
use kogu_tool::{Content, Field, Kind, Problem, Value, Wants, format};
use kogu_ui::{
    assets::IconName,
    elements::{caption, quiet_icon},
    notices,
    theme::BODY,
};

use crate::{Form, form::part};

/// The largest file that becomes a text in an editor, in bytes. The editor shows a longer
/// text too slowly.
const TEXT_LIMIT: u64 = 10_000_000;

/// What the disk contains at a path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Facts {
    /// The background reads the disk.
    Unknown,
    File {
        size: u64,
    },
    Folder,
    /// The app cannot read the path. The text explains the reason.
    Unreadable(String),
}

impl Facts {
    /// Reads the disk. A disk in the network can be slow.
    fn read(path: &Path) -> Result<Self, Problem> {
        let explain = |error: io::Error| Problem::unreadable(path, &error);
        let metadata = fs::metadata(path).map_err(explain)?;
        Ok(if metadata.is_dir() {
            Self::Folder
        } else {
            let size = metadata.len();
            Self::File { size }
        })
    }

    pub fn icon(&self) -> IconName {
        match self {
            Self::Folder => IconName::Folder,
            Self::Unreadable(_) => IconName::TriangleAlert,
            Self::Unknown | Self::File { .. } => IconName::File,
        }
    }

    /// Returns the size, or the reason why the app has none.
    pub fn text(&self) -> String {
        match self {
            Self::Unknown | Self::Folder => String::new(),
            Self::File { size } => format::bytes(*size),
            Self::Unreadable(reason) => reason.clone(),
        }
    }
}

fn takes_files(wants: Wants) -> bool {
    matches!(wants, Wants::File | Wants::Files | Wants::Any)
}

fn takes_folders(wants: Wants) -> bool {
    matches!(wants, Wants::Folder | Wants::Folders | Wants::Any)
}

pub(crate) fn takes_many(wants: Wants) -> bool {
    matches!(wants, Wants::Files | Wants::Folders | Wants::Any)
}

/// Returns what a field accepts from the disk.
fn wants(field: &Field) -> Option<Wants> {
    match field.kind {
        Kind::Text { .. } | Kind::Content { .. } => Some(Wants::File),
        Kind::Paths { wants, .. } => Some(wants),
        _ => None,
    }
}

/// The paths that a field accepts, and the reason for the first refusal.
struct Sorted {
    accepted: Vec<(PathBuf, Facts)>,
    refusal: Option<Problem>,
}

/// Compares paths with the wishes of a field. The function reads the disk.
fn sort(paths: Vec<PathBuf>, wants: Wants) -> Sorted {
    let mut accepted = Vec::new();
    let mut refusal = None;
    for path in paths {
        let name = format::file_name(&path);
        let refused = match Facts::read(&path) {
            Ok(Facts::Folder) if !takes_folders(wants) => {
                Problem::new(format!("{name} is a folder.")).hint("Choose a file.")
            }
            Ok(Facts::File { .. }) if !takes_files(wants) => {
                Problem::new(format!("{name} is a file.")).hint("Choose a folder.")
            }
            Ok(facts) => {
                accepted.push((path, facts));
                continue;
            }
            Err(problem) => problem,
        };
        refusal.get_or_insert(refused);
    }
    Sorted { accepted, refusal }
}

impl Form {
    /// Lets the user select files or folders for a field.
    pub(crate) fn choose(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(wants) = self
            .position(id)
            .and_then(|index| wants(&self.fields[index]))
        else {
            return;
        };
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: takes_files(wants),
            directories: takes_folders(wants),
            multiple: takes_many(wants),
            prompt: Some("Choose".into()),
        });
        cx.spawn_in(window, async move |form, cx| match selection.await {
            Ok(Ok(Some(paths))) => {
                let _ = form.update_in(cx, |form, window, cx| form.receive(id, paths, window, cx));
            }
            Ok(Err(error)) => {
                let _ = form.update_in(cx, |_, window, cx| {
                    notices::show_error("macOS shows no panel", error.to_string(), window, cx);
                });
            }
            // The user canceled the panel.
            Ok(Ok(None)) | Err(_) => {}
        })
        .detach();
    }

    /// Gives the files of the clipboard to a field. `or_picture` also allows an image, which
    /// replaces the files.
    pub(crate) fn paste_files(
        &mut self,
        id: &'static str,
        or_picture: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let item = cx.read_from_clipboard();
        let entries = item.iter().flat_map(|item| item.entries());
        let paths: Vec<PathBuf> = entries
            .clone()
            .filter_map(|entry| match entry {
                ClipboardEntry::ExternalPaths(paths) => Some(paths.paths()),
                _ => None,
            })
            .flatten()
            .cloned()
            .collect();
        let mut pictures = entries.filter_map(|entry| match entry {
            ClipboardEntry::Image(image) if !image.bytes.is_empty() => Some(&image.bytes),
            _ => None,
        });
        if !paths.is_empty() {
            self.receive(id, paths, window, cx);
        } else if or_picture && let Some(bytes) = pictures.next() {
            self.change(id, Value::Picture(bytes.as_slice().into()), cx);
            self.go_to(id, None, window, cx);
        } else {
            let (title, message) = if or_picture {
                let title = "The clipboard has no file and no image";
                (title, "Copy a file or an image first.")
            } else {
                let title = "The clipboard has no file";
                (title, "Copy a file in the Finder first.")
            };
            notices::inform(title, message, window, cx);
        }
    }

    /// Checks paths in the background, and gives the suitable ones to a field.
    pub(crate) fn receive(
        &mut self,
        id: &'static str,
        paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(field) = self.position(id).map(|index| self.fields[index].clone()) else {
            return;
        };
        let Some(wants) = wants(&field) else {
            return;
        };
        if paths.len() > 1 && !takes_many(wants) {
            let title = format!("{} takes one item", field.label);
            notices::inform(title, "Choose or drop only one.", window, cx);
            return;
        }
        let is_text = matches!(field.kind, Kind::Text { .. });
        let work = cx.background_spawn(async move {
            let sorted = sort(paths, wants);
            let text = match sorted.accepted.first() {
                Some((path, _)) if is_text => {
                    let text = Content::File(path).text(TEXT_LIMIT);
                    Some(text.map(Arc::from))
                }
                _ => None,
            };
            (sorted, text)
        });
        let task = cx.spawn_in(window, async move |form, cx| {
            let (sorted, text) = work.await;
            let _ = form.update_in(cx, |form, window, cx| {
                // The field can have another type after a change of the mode.
                let is_present = form
                    .position(id)
                    .is_some_and(|index| form.fields[index].kind == field.kind);
                if !is_present {
                    return;
                }
                let refusal = match text {
                    Some(Ok(text)) => {
                        form.enter_text(id, text, window, cx);
                        sorted.refusal
                    }
                    Some(Err(problem)) => Some(problem),
                    None => {
                        form.accept(id, sorted.accepted, takes_many(wants), window, cx);
                        sorted.refusal
                    }
                };
                if let Some(problem) = refusal {
                    notices::show_error(problem.message, problem.hint, window, cx);
                }
            });
        });
        match self.text_control(id) {
            Some(control) => control.reading = Some(task),
            // Each drop adds its files, so none cancels an earlier one.
            None => task.detach(),
        }
    }

    /// Stores paths. A field for one path replaces the earlier one.
    fn accept(
        &mut self,
        id: &'static str,
        accepted: Vec<(PathBuf, Facts)>,
        is_list: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if accepted.is_empty() {
            return;
        }
        let mut paths = if is_list {
            self.input.paths(id).to_vec()
        } else {
            Vec::new()
        };
        for (path, facts) in accepted {
            if !paths.contains(&path) {
                paths.push(path.clone());
            }
            self.facts.insert(path, facts);
        }
        self.change(id, Value::Paths(paths), cx);
        // The editor of a text disappears, so the file receives its focus.
        self.go_to(id, None, window, cx);
    }

    /// Reads the size of the paths that the page set.
    pub(crate) fn inspect_new_paths(&mut self, cx: &mut Context<Self>) {
        let paths: Vec<PathBuf> = self
            .fields
            .iter()
            .flat_map(|field| self.input.paths(field.id))
            .filter(|path| !self.facts.contains_key(*path))
            .cloned()
            .collect();
        if paths.is_empty() {
            return;
        }
        for path in &paths {
            self.facts.insert(path.clone(), Facts::Unknown);
        }
        let work = cx.background_spawn(async move {
            let read = |path: PathBuf| {
                let facts = Facts::read(&path);
                let facts = facts.unwrap_or_else(|problem| Facts::Unreadable(problem.message));
                (path, facts)
            };
            paths.into_iter().map(read).collect::<Vec<_>>()
        });
        cx.spawn(async move |form, cx| {
            let facts = work.await;
            let _ = form.update(cx, |form, cx| {
                form.facts.extend(facts);
                cx.notify();
            });
        })
        .detach();
    }

    /// Shows the file in the place of a text.
    ///
    /// The component `Attachment` has no role and no name for VoiceOver.
    pub(crate) fn render_file(
        &self,
        field: &Field,
        focus: &FocusHandle,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = field.id;
        let Some(path) = self.input.paths(id).first().cloned() else {
            return div().into_any_element();
        };
        let facts = self.facts.get(&path).unwrap_or(&Facts::Unknown);
        let folder = path.parent().map(|folder| folder.display().to_string());
        let remove = Button::new(part(id, "remove"))
            .outline()
            .small()
            .label("Remove")
            .on_click(cx.listener(move |form, _, window, cx| form.remove_file(id, window, cx)));
        let ring = cx.theme().ring;
        let shown = path.clone();
        let reveal = Button::new(part(id, "reveal"))
            .outline()
            .small()
            .label("Show in Finder")
            .on_click(move |_, _, cx| cx.reveal_path(&shown));
        v_flex()
            .id(part(id, "file"))
            .test_support()
            .track_focus(focus)
            .role(Role::Group)
            .aria_label(format!("File {}", format::file_name(&path)))
            .on_key_down(cx.listener(move |form, event: &KeyDownEvent, window, cx| {
                let key = &event.keystroke;
                if matches!(key.key.as_str(), "backspace" | "delete") && !key.modifiers.modified() {
                    cx.stop_propagation();
                    form.remove_file(id, window, cx);
                }
            }))
            .flex_1()
            .min_h_0()
            .items_center()
            .justify_center()
            .gap_3()
            .p_4()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().input)
            .focus(|style| style.border_color(ring))
            .child(
                h_flex()
                    .max_w_full()
                    .gap_2()
                    .child(quiet_icon(facts.icon(), cx).flex_none())
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(BODY)
                            .font_semibold()
                            .child(format::file_name(&path)),
                    )
                    .child(caption(facts.text(), cx).flex_none()),
            )
            .children(folder.map(|folder| caption(folder, cx).max_w_full().truncate()))
            .child(h_flex().gap_2().child(remove).child(reveal))
            .into_any_element()
    }
}
