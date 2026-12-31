//! The file of the editor: opening, saving, and the changes of other programs.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use gpui_kit::{App, Context, PathPromptOptions, Window};
use kogu_files::hex::{Document, Saved};
use kogu_tool::{Problem, format};
use kogu_ui::notices;

use super::{HexEvent, HexView, OpenFile, Selection, job::JobKind, lock};
use crate::ui::dialogs;

/// Why the editor cannot save or show the file.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Trouble {
    pub problem: Problem,
    /// Whether the file can have another content than the editor. Otherwise a save failed.
    pub is_outdated: bool,
    /// Whether the editor still has all bytes for a file with another name.
    pub can_save_as: bool,
}

impl Trouble {
    fn outdated(name: &str, is_changed: bool, can_save_as: bool) -> Self {
        let hint = match (is_changed, can_save_as) {
            (false, _) => "Open the file again to see its present content.",
            (true, true) => "Save your changes with another name, or discard them.",
            (true, false) => "Open the file again, and repeat your changes.",
        };
        // The check fails for a changed file, and for a file that the app cannot compare.
        let message = format!("Kogu cannot confirm that {name} still has the opened content.");
        Self {
            problem: Problem::new(message).hint(hint),
            is_outdated: true,
            can_save_as,
        }
    }
}

/// Explains which names keep the old content after a save.
fn other_names(count: u64) -> Option<String> {
    match count {
        0 => None,
        1 => Some("The file has 1 other name, which keeps the old content.".to_owned()),
        _ => Some(format!(
            "The file has {} other names, which keep the old content.",
            format::number(count)
        )),
    }
}

impl HexView {
    /// Shows another file, or no file. If the present file has changes, the editor asks
    /// first, and keeps it until the answer.
    pub fn request(&mut self, path: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let present = self.path().map(PathBuf::from);
        if self.is_opening() {
            if self.opened_path() == path.as_deref() {
                return;
            }
            // The last request decides, also if it asks for the present file.
            self.job = None;
            if path == present {
                cx.emit(HexEvent::Source(present.clone()));
                cx.notify();
            }
        }
        if path == present {
            return;
        }
        if self.refuses_change(cx) {
            cx.emit(HexEvent::Source(present));
            return;
        }
        let Some((loss, name)) = self.unsaved() else {
            self.replace(path, window, cx);
            return;
        };
        cx.emit(HexEvent::Source(present));
        let view = cx.weak_entity();
        let discard = move |window: &mut Window, cx: &mut App| {
            // The window can be closed.
            let _ = view.update(cx, |view, cx| view.replace(path.clone(), window, cx));
        };
        // The page moves the focus after the request.
        window.defer(cx, move |window, cx| {
            let title = format!("Discard the changes in {name}?");
            dialogs::confirm(title, "Discard", loss, discard, window, cx);
        });
    }

    /// Returns what the user loses without a save, and the name of the file.
    pub fn unsaved(&self) -> Option<(String, String)> {
        let file = self.file.as_ref()?;
        Some((file.loss()?, file.name()))
    }

    /// Shows another file, or no file, without a question. A job can start while the user
    /// reads the question of [`Self::request`]. The present file then stays, because the
    /// result of a save would disappear with it.
    fn replace(&mut self, path: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(reason) = self.obstacle() {
            let name = self.file.as_ref().map(OpenFile::name).unwrap_or_default();
            // The end of the job replaces the message in the last line.
            notices::inform(format!("Kogu did not close {name}"), reason, window, cx);
            return;
        }
        if let Some(path) = path {
            self.open(path, window, cx);
        } else {
            self.job = None;
            self.file = None;
            self.start_again(cx);
            cx.emit(HexEvent::Source(None));
        }
    }

    fn open(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let target = path.clone();
        self.begin(
            JobKind::Open(path.clone()),
            move |_| Document::open(&target),
            move |this, result, window, cx| match result {
                Ok(document) => {
                    this.file = Some(OpenFile::new(path.clone(), document));
                    this.start_again(cx);
                    this.wants_focus = true;
                    cx.emit(HexEvent::Source(Some(path)));
                }
                Err(problem) if problem.is_canceled() => {}
                Err(problem) if this.is_open() => {
                    let title = format!("Could not open {}", format::file_name(&path));
                    let message = format!("{} {}", problem.message, problem.hint);
                    notices::show_error(title, message, window, cx);
                    cx.emit(HexEvent::Source(this.path().map(PathBuf::from)));
                }
                Err(problem) => cx.emit(HexEvent::Failed(problem)),
            },
            window,
            cx,
        );
    }

    /// Forgets everything that belongs to the bytes of the last file.
    fn start_again(&mut self, cx: &mut Context<Self>) {
        self.trouble = None;
        self.scroll = Default::default();
        self.renew(cx);
        self.select(Selection::default(), cx);
    }

    /// Lets the user choose another file.
    pub(super) fn choose_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let options = PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        };
        let paths = cx.prompt_for_paths(options);
        cx.spawn_in(window, async move |this, cx| {
            // The user canceled the panel, or macOS closed it with the window.
            let Ok(Ok(Some(paths))) = paths.await else {
                return;
            };
            let _ = this.update_in(cx, |this, window, cx| {
                this.request(paths.into_iter().next(), window, cx);
            });
        })
        .detach();
    }

    /// Writes the changes into the file.
    pub fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.refuses_change(cx) {
            return;
        }
        let Some(file) = &self.file else { return };
        if file.changes.is_empty() {
            self.say("The file has no changes.", cx);
            return;
        }
        let (document, path) = (Arc::clone(&file.document), file.path.clone());
        self.typing.digit = None;
        self.begin(
            JobKind::Save(path),
            move |control| lock(&document).save(control),
            Self::finish_save,
            window,
            cx,
        );
        self.tell_loss(cx);
    }

    /// Writes the bytes into another file, and continues with it.
    pub fn save_as(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.refuses_change(cx) {
            return;
        }
        let Some(file) = &self.file else { return };
        let document = Arc::clone(&file.document);
        let folder = file.path.parent().unwrap_or(&file.path).to_path_buf();
        let selection = cx.prompt_for_new_path(&folder, Some(&file.name()));
        cx.spawn_in(window, async move |this, cx| {
            // The user canceled the panel, or macOS closed it with the window.
            let Ok(Ok(Some(path))) = selection.await else {
                return;
            };
            let _ = this.update_in(cx, |this, window, cx| {
                // The panel does not block the window, so the user can open another file.
                let file = this.file.as_ref();
                let is_same = file.is_some_and(|file| Arc::ptr_eq(&file.document, &document));
                if is_same && !this.is_busy() {
                    this.save_to(document, path, window, cx);
                    return;
                }
                let title = format!("Could not save {}", format::file_name(&path));
                let reason = if is_same {
                    "The editor was busy when the panel closed, so Kogu saved nothing."
                } else {
                    "The file changed while the panel was open, so Kogu saved nothing."
                };
                notices::show_error(title, reason, window, cx);
            });
        })
        .detach();
    }

    fn save_to(
        &mut self,
        document: Arc<Mutex<Document>>,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = path.clone();
        self.typing.digit = None;
        self.begin(
            JobKind::Save(path.clone()),
            move |control| lock(&document).save_as(&target, control),
            move |this, result, window, cx| {
                if let (Ok(_), Some(file)) = (&result, &mut this.file) {
                    file.path.clone_from(&path);
                    cx.emit(HexEvent::Source(Some(path)));
                }
                this.finish_save(result, window, cx);
            },
            window,
            cx,
        );
        self.tell_loss(cx);
    }

    fn finish_save(
        &mut self,
        result: Result<Saved, Problem>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.renew(cx);
        match result {
            Ok(saved) => {
                self.trouble = None;
                let name = self.file.as_ref().map(OpenFile::name).unwrap_or_default();
                let title = format!("Saved {name}");
                let mut text = format!("{title}.");
                if let Some(names) = other_names(saved.other_names) {
                    text = format!("{text} {names}");
                    notices::inform(title, names, window, cx);
                }
                self.say(text, cx);
            }
            Err(problem) if problem.is_canceled() => {
                self.say("The save stopped. The file has its old content.", cx);
            }
            Err(problem) => {
                let file = self.file.as_ref();
                let can_save_as = file.is_some_and(|it| lock(&it.document).has_old_content());
                self.trouble = Some(Trouble {
                    problem,
                    is_outdated: false,
                    can_save_as,
                });
            }
        }
    }

    /// Checks whether the file still has the content that the editor knows.
    pub fn check_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = self.file.as_ref().filter(|_| !self.is_saving()) else {
            return;
        };
        let (document, name) = (Arc::clone(&file.document), file.name());
        let expected = Arc::clone(&document);
        let check = move || {
            let document = lock(&document);
            (document.is_outdated(), document.has_old_content())
        };
        let check = crate::work::perform(check, cx);
        cx.spawn_in(window, async move |this, cx| {
            let (is_outdated, can_save_as) = check.await.unwrap_or((false, true));
            // The window can be closed.
            let _ = this.update(cx, |this, cx| {
                let file = this.file.as_ref();
                let is_same = file.is_some_and(|file| Arc::ptr_eq(&file.document, &expected));
                if is_outdated && is_same && this.trouble.is_none() {
                    let is_changed = this.is_changed();
                    this.trouble = Some(Trouble::outdated(&name, is_changed, can_save_as));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Reads the file from the disk again. The editor asks before it removes changes.
    pub fn reopen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.path().map(PathBuf::from).filter(|_| !self.is_busy()) else {
            return;
        };
        let Some((loss, name)) = self.unsaved() else {
            self.open(path, window, cx);
            return;
        };
        let view = cx.weak_entity();
        let discard = move |window: &mut Window, cx: &mut App| {
            // The window can be closed.
            let _ = view.update(cx, |view, cx| {
                view.replace(Some(path.clone()), window, cx);
            });
        };
        let title = format!("Discard the changes in {name}?");
        dialogs::confirm(title, "Discard", loss, discard, window, cx);
    }

    pub(super) fn dismiss_trouble(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.trouble = None;
        self.focus(window, cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hint_for_a_new_state_contains_only_possible_steps() {
        let hint = |is_changed, can_save_as| {
            let trouble = Trouble::outdated("data.bin", is_changed, can_save_as);
            assert_eq!(trouble.can_save_as, can_save_as);
            trouble.problem.hint
        };
        let another_name = "Save your changes with another name, or discard them.";
        assert_eq!(hint(true, true), another_name);
        assert_eq!(
            hint(true, false),
            "Open the file again, and repeat your changes."
        );
        for can_save_as in [true, false] {
            assert_eq!(
                hint(false, can_save_as),
                "Open the file again to see its present content."
            );
        }
    }

    #[test]
    fn the_other_names_have_a_sentence() {
        assert_eq!(other_names(0), None);
        let one = other_names(1).unwrap();
        assert_eq!(
            one,
            "The file has 1 other name, which keeps the old content."
        );
        let two = other_names(2).unwrap();
        assert_eq!(
            two,
            "The file has 2 other names, which keep the old content."
        );
    }
}
