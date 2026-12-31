//! The way of the files of a result to the Trash.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use kogu::work::Held;
use kogu_report::ReportEvent;
use tempfile::TempDir;

use super::*;

/// The files, and the names in the invented Trash.
struct Folder {
    folder: TempDir,
    trash: Arc<Mutex<Vec<String>>>,
}

impl Folder {
    /// Shows the page with the files. The invented Trash deletes the files, but no file
    /// whose name starts with `locked`.
    fn new(names: &[&str], desk: &mut Desk) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let trash: Arc<Mutex<Vec<String>>> = Arc::default();
        for name in names {
            std::fs::write(folder.path().join(name), "1234").unwrap();
        }
        let this = Self {
            folder,
            trash: trash.clone(),
        };
        desk.cx.update(|cx| {
            cx.set_global(Trash::new(move |path| {
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                if name.starts_with("locked") {
                    return Err("The file is locked.".to_owned());
                }
                std::fs::remove_file(path).map_err(|error| error.to_string())?;
                trash.lock().unwrap().push(name);
                Ok(())
            }));
        });
        desk.open("copies");
        desk.fill("files", this.paths(names));
        this
    }

    fn paths(&self, names: &[&str]) -> Vec<PathBuf> {
        let path = |name: &&str| self.folder.path().join(name);
        names.iter().map(path).collect()
    }

    /// Asks to remove files, as the button of the list does.
    fn remove(&self, names: &[&str], desk: &mut Desk) {
        let (page, paths) = (desk.page(), self.paths(names));
        desk.start(|_, cx| {
            let report = page.read(cx).report().clone();
            report.update(cx, |_, cx| cx.emit(ReportEvent::Trash(paths)));
        });
    }

    fn trash(&self) -> Vec<String> {
        self.trash.lock().unwrap().clone()
    }
}

impl Desk<'_> {
    /// Returns the number of the files in the result.
    fn files(&mut self) -> usize {
        let count = self.result(|report| match &report.parts[0] {
            kogu_tool::Part::Files(files) => files.groups[0].files.len(),
            part => panic!("{part:?} is no list of files"),
        });
        count.unwrap()
    }
}

#[gpui_kit::test]
fn the_files_move_after_a_question(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let folder = Folder::new(&["a", "b", "c"], &mut desk);
    assert_eq!(desk.files(), 3);
    folder.remove(&["a", "b"], &mut desk);
    assert!(desk.has_dialog());
    desk.press("enter");
    assert!(folder.trash().is_empty(), "the first focus is on Cancel");

    folder.remove(&["a", "b"], &mut desk);
    desk.click("perform");
    assert_eq!(folder.trash(), ["a", "b"]);
    assert_eq!(desk.files(), 1, "the tool runs again");
}

#[gpui_kit::test]
fn a_failed_check_moves_no_file(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let folder = Folder::new(&["a", "keep"], &mut desk);
    folder.remove(&["a", "keep"], &mut desk);
    desk.click("perform");
    assert!(folder.trash().is_empty());
    assert_eq!(desk.files(), 2);
}

#[gpui_kit::test]
fn the_failure_of_one_file_stops_the_others(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let folder = Folder::new(&["a", "locked", "z"], &mut desk);
    folder.remove(&["a", "locked", "z"], &mut desk);
    desk.click("perform");
    assert_eq!(folder.trash(), ["a"]);
    assert_eq!(desk.files(), 2);
}

#[gpui_kit::test]
fn a_file_that_changed_after_the_check_stays(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let folder = Folder::new(&["a", "b", "c"], &mut desk);
    let (trash, second) = (folder.trash.clone(), folder.folder.path().join("b"));
    desk.cx.update(|cx| {
        cx.set_global(Trash::new(move |path| {
            std::fs::remove_file(path).map_err(|error| error.to_string())?;
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            trash.lock().unwrap().push(name);
            std::fs::write(&second, "new content").map_err(|error| error.to_string())
        }));
    });
    folder.remove(&["a", "b", "c"], &mut desk);
    desk.click("perform");
    assert_eq!(folder.trash(), ["a"]);
    assert_eq!(desk.files(), 2);
}

#[gpui_kit::test]
fn the_user_stops_the_check(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let folder = Folder::new(&["a"], &mut desk);
    folder.remove(&["a"], &mut desk);
    let held = desk.cx.update(Held::install);
    desk.start(|window, cx| window.click("perform", cx));
    assert!(desk.has("progress"));
    desk.press("cmd-.");
    assert!(held.run_next());
    desk.wait(DELAY);
    assert!(folder.trash().is_empty());
    assert!(!desk.has("progress"));
    assert_eq!(desk.files(), 1);
}

#[gpui_kit::test]
fn a_second_click_opens_no_second_question(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let folder = Folder::new(&["a", "b"], &mut desk);
    let held = desk.cx.update(Held::install);
    folder.remove(&["a"], &mut desk);
    folder.remove(&["a"], &mut desk);
    assert_eq!(held.count(), 1, "the app reads the sizes once");
    assert!(held.run_next());
    desk.wait(DELAY);
    assert!(desk.has_dialog());
    folder.remove(&["a"], &mut desk);
    assert_eq!(held.count(), 0);
    desk.click("cancel");
    assert!(!desk.has_dialog());
    // The next question is possible after the answer.
    folder.remove(&["a"], &mut desk);
    assert_eq!(held.count(), 1);
}

#[gpui_kit::test]
fn a_question_belongs_to_one_result(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let folder = Folder::new(&["a", "b"], &mut desk);
    folder.remove(&["a"], &mut desk);
    desk.fill("files", folder.paths(&["b", "a"]));
    assert_eq!(desk.notices(), 0);
    desk.click("perform");
    assert_eq!(desk.notices(), 1, "the user learns why the file stays");
    assert!(folder.trash().is_empty());

    // The result changes before the app knows the sizes.
    desk.act(|window, cx| window.clear_notifications(cx));
    let held = desk.cx.update(Held::install);
    folder.remove(&["a"], &mut desk);
    desk.cx.update(|cx| cx.remove_global::<Held>());
    desk.fill("files", folder.paths(&["a", "b"]));
    assert!(held.run_next());
    desk.wait(DELAY);
    assert!(!desk.has_dialog());
    assert_eq!(desk.notices(), 1);
}

#[gpui_kit::test]
fn the_end_of_a_move_replaces_no_other_result(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let folder = Folder::new(&["a", "b", "c", "d", "e"], &mut desk);
    // The next result is there before the end of the move, or it arrives later.
    for (file, is_late) in [("a", false), ("b", true)] {
        desk.fill("files", folder.paths(&["a", "b", "c"]));
        folder.remove(&[file], &mut desk);
        let held = desk.cx.update(Held::install);
        desk.start(|window, cx| window.click("perform", cx));
        desk.cx.update(|cx| cx.remove_global::<Held>());
        desk.change("files", folder.paths(&["d", "e"]));
        if !is_late {
            desk.wait(DELAY);
        }
        assert!(held.run_next());
        desk.wait(DELAY);
        assert_eq!(folder.trash().last().map(String::as_str), Some(file));
        let Outcome::Report(input) = desk.outcome() else {
            panic!("the tool has a result");
        };
        assert_eq!(input.paths("files"), folder.paths(&["d", "e"]));
        assert_eq!(desk.files(), 2);
    }
}

#[gpui_kit::test]
fn the_keys_work_after_the_keyboard_moved_the_files(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let folder = Folder::new(&["a", "b", "c"], &mut desk);
    // A selected file is necessary for the button.
    desk.click(("file", 0_usize));
    desk.press("space");
    desk.tab_to("Move to Trash…");
    desk.press("enter");
    assert!(desk.has_dialog());
    desk.press("tab");
    desk.press("enter");
    assert_eq!(folder.trash().len(), 1);
    assert!(!desk.has_dialog());
    desk.press("cmd-n");
    assert_eq!(desk.tool(), None);
}
