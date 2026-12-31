//! The hex editor while it opens or saves a file.

use std::{
    fs,
    path::{Path, PathBuf},
};

use gpui_kit::{TestAppContext, component::WindowExt as _, test::TestWindowExt as _};
use kogu::{
    ui::{SAVE_STOP_LIMIT, hex::HexView, sidebar::Activity},
    work::Held,
};
use tempfile::TempDir;

use super::{
    DELAY, Desk,
    hex::{rising, write},
};

impl Desk<'_> {
    /// Asks the editor for another file, as a drop does. No time passes.
    fn request(&mut self, path: &Path) {
        let (page, path) = (self.page(), path.to_path_buf());
        self.start(|window, cx| {
            let hex = page.read(cx).hex(cx).unwrap().clone();
            hex.update(cx, |hex, cx| hex.request(Some(path), window, cx));
        });
    }

    /// Runs all waiting jobs.
    fn finish(&mut self, held: &Held) {
        while held.run_next() {
            self.wait(DELAY);
        }
        self.act(|_, _| {});
    }
}

#[gpui_kit::test]
fn the_bytes_stay_while_another_file_opens(cx: &mut TestAppContext) {
    let (mut desk, folder, path) = Desk::hex(cx, &rising(64));
    let other = write(&folder, "other.bin", b"xyz");
    desk.press("right");
    let held = desk.cx.update(Held::install);
    desk.request(&other);
    let text = "Kogu opens a file. Select “Stop” to change the present one.";
    desk.write_text("41");
    assert_eq!(desk.status(), text);
    desk.set_clipboard("41 42");
    desk.click("typing-insert");
    for key in ["cmd-v", "cmd-x", "backspace", "delete", "cmd-z", "cmd-s"] {
        desk.press(key);
        assert!(!desk.view(HexView::is_changed), "{key}");
    }
    let is_disabled = desk.start(|window, _| window.find("hex-undo").disabled());
    assert_eq!(is_disabled, Some(true));
    // The user can still read the bytes.
    desk.act(|window, cx| window.click("hex-grid", cx));
    desk.press_all(&["cmd-up", "shift-right"]);
    assert_eq!(desk.selection(), (0, 1));

    // A stop returns to the file, and the result arrives too late.
    assert!(desk.has("hex-stop"));
    desk.press("cmd-.");
    assert!(!desk.has("hex-stop"));
    assert_eq!(desk.input().paths("source"), std::slice::from_ref(&path));
    desk.press("cmd-up");
    desk.click("typing-overwrite");
    desk.act(|window, cx| window.click("hex-grid", cx));
    desk.press_all(&["shift-tab", "cmd-up"]);
    desk.write_text("41");
    desk.finish(&held);
    assert_eq!(desk.bytes()[..2], [0x41, 1]);
    assert_eq!(
        desk.view(|view| view.path().map(Path::to_path_buf)),
        Some(path)
    );
}

#[gpui_kit::test]
fn a_stop_forgets_the_file_that_did_not_open(cx: &mut TestAppContext) {
    let (mut desk, folder, _) = Desk::hex(cx, b"abc");
    let other = write(&folder, "other.bin", b"xyz");
    desk.press("shift-cmd-backspace");
    let held = desk.cx.update(Held::install);
    desk.edit_file(&other);
    desk.press("cmd-.");
    desk.finish(&held);
    assert!(!desk.has("hex-editor"));
    assert!(desk.input().paths("source").is_empty());
}

#[gpui_kit::test]
fn the_bytes_stay_while_the_file_opens_again(cx: &mut TestAppContext) {
    let (mut desk, _folder, path) = Desk::hex(cx, b"abc");
    fs::write(&path, b"other").unwrap();
    let held = desk.cx.update(Held::install);
    let page = desk.page();
    desk.act(|window, cx| {
        let hex = page.read(cx).hex(cx).unwrap().clone();
        hex.update(cx, |hex, cx| hex.reopen(window, cx));
    });
    desk.write_text("41");
    assert_eq!(desk.bytes(), b"abc");
    // A search would end the job.
    desk.press("cmd-f");
    desk.write_text("c");
    desk.press("enter");
    desk.finish(&held);
    assert_eq!(desk.bytes(), b"other");
}

#[gpui_kit::test]
fn another_file_never_gets_the_name_from_the_panel(cx: &mut TestAppContext) {
    let (mut desk, folder, path) = Desk::hex(cx, b"abc");
    let other = write(&folder, "other.bin", b"xyz");
    let target = path.with_file_name("target.bin");
    fs::write(&target, b"old").unwrap();
    // The other file is open, or it still opens.
    for is_open in [false, true] {
        desk.request(&path);
        desk.wait(DELAY);
        desk.press("shift-cmd-s");
        let held = desk.cx.update(Held::install);
        desk.request(&other);
        if is_open {
            desk.finish(&held);
        }
        let chosen = target.clone();
        desk.act(|window, cx| window.clear_notifications(cx));
        desk.cx.simulate_new_path_selection(move |_| Some(chosen));
        desk.wait(DELAY);
        assert_eq!(desk.notices(), 1, "the user learns about the failure");
        desk.finish(&held);
        assert_eq!(fs::read(&target).unwrap(), b"old");
        assert_eq!(desk.bytes(), b"xyz");
        desk.cx.update(|cx| cx.remove_global::<Held>());
    }
}

/// Starts to write an unchanged file under another name, and returns the new path.
fn save_a_copy(desk: &mut Desk<'_>, path: &Path) -> (Held, PathBuf) {
    let target = path.with_file_name("copy.bin");
    desk.press("shift-cmd-s");
    let held = desk.cx.update(Held::install);
    let chosen = target.clone();
    desk.cx.simulate_new_path_selection(move |_| Some(chosen));
    desk.wait(DELAY);
    assert_eq!(held.count(), 1);
    (held, target)
}

fn names(folder: &TempDir) -> Vec<String> {
    let entries = fs::read_dir(folder.path()).unwrap();
    let name = |entry: std::io::Result<fs::DirEntry>| entry.unwrap().file_name();
    let mut names: Vec<_> = entries
        .map(|entry| name(entry).into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[gpui_kit::test]
fn the_window_closes_only_after_the_end_of_a_save(cx: &mut TestAppContext) {
    let (mut desk, folder, path) = Desk::hex(cx, b"abc");
    let question = desk.question();
    let (held, _) = save_a_copy(&mut desk, &path);
    assert!(!question.can_quit());
    assert!(desk.has_dialog());
    desk.click("cancel");
    desk.press("cmd-w");
    assert!(desk.has_dialog() && desk.has_window());
    desk.click("perform");
    assert!(desk.has_window(), "the save did not end");
    assert!(!question.can_quit());
    assert!(!desk.has_dialog(), "the user already answered");
    assert!(held.run_next());
    desk.wait(DELAY);
    assert!(!desk.has_window());
    assert!(question.can_quit());
    assert_eq!(names(&folder), ["data.bin"], "the save stopped");
}

#[gpui_kit::test]
fn a_save_without_an_end_does_not_keep_the_window_forever(cx: &mut TestAppContext) {
    let (mut desk, _folder, path) = Desk::hex(cx, b"abc");
    let _held = save_a_copy(&mut desk, &path);
    desk.press("cmd-q");
    desk.click("perform");
    assert!(desk.has_window());
    desk.wait(SAVE_STOP_LIMIT);
    assert!(!desk.has_window());
}

#[gpui_kit::test]
fn a_finished_save_needs_no_question(cx: &mut TestAppContext) {
    let (mut desk, folder, path) = Desk::hex(cx, b"abc");
    let question = desk.question();
    let (held, target) = save_a_copy(&mut desk, &path);
    let hex = desk.page();
    // The save continues while another tool is visible.
    desk.open("letters");
    let is_saving = desk.cx.update(|cx| hex.read(cx).activity(cx));
    assert_eq!(is_saving, Some(Activity::Running));
    assert!(!question.can_quit());
    desk.click("cancel");
    desk.finish(&held);
    assert_eq!(fs::read(&target).unwrap(), b"abc");
    assert_eq!(names(&folder), ["copy.bin", "data.bin"]);
    assert!(question.can_quit());
}

#[gpui_kit::test]
fn the_last_request_decides_which_file_opens(cx: &mut TestAppContext) {
    let (mut desk, folder, path) = Desk::hex(cx, b"abc");
    let other = write(&folder, "other.bin", b"xyz");
    let third = write(&folder, "third.bin", b"123");
    let held = desk.cx.update(Held::install);
    // The request for the present file keeps it.
    desk.request(&other);
    desk.fill("source", vec![path.clone()]);
    desk.finish(&held);
    assert_eq!(desk.bytes(), b"abc");
    assert_eq!(desk.input().paths("source"), std::slice::from_ref(&path));

    desk.request(&other);
    desk.request(&third);
    desk.finish(&held);
    assert_eq!(desk.bytes(), b"123");
    assert_eq!(desk.input().paths("source"), [third]);

    // The same request does not start again.
    desk.request(&other);
    desk.request(&other);
    assert_eq!(held.count(), 1);
    desk.finish(&held);
    assert_eq!(desk.bytes(), b"xyz");
}

#[gpui_kit::test]
fn an_empty_form_ends_the_first_opening(cx: &mut TestAppContext) {
    let (mut desk, _folder, path) = Desk::hex(cx, b"abc");
    desk.press("shift-cmd-backspace");
    let held = desk.cx.update(Held::install);
    desk.edit_file(&path);
    desk.press("shift-cmd-backspace");
    desk.finish(&held);
    assert!(!desk.has("hex-editor"));
}

#[gpui_kit::test]
fn a_discard_during_a_save_loses_nothing(cx: &mut TestAppContext) {
    let (mut desk, folder, path) = Desk::hex(cx, b"abc");
    let other = write(&folder, "other.bin", b"xyz");
    // The user closes the file, or opens another one.
    for (next, name) in [(None, "first.bin"), (Some(&other), "second.bin")] {
        desk.press("cmd-up");
        desk.write_text(if next.is_none() { "41" } else { "42" });
        let bytes = desk.bytes();
        desk.press("shift-cmd-s");
        match next {
            Some(next) => desk.request(next),
            None => desk.press("shift-cmd-backspace"),
        }
        assert!(desk.has_dialog());
        // The save starts while the question is open.
        let held = desk.cx.update(Held::install);
        let target = path.with_file_name(name);
        let chosen = target.clone();
        desk.cx.simulate_new_path_selection(move |_| Some(chosen));
        desk.wait(DELAY);
        assert_eq!(held.count(), 1);
        assert_eq!(desk.notices(), 0);
        desk.click("perform");
        assert!(!desk.has_dialog());
        assert_eq!(desk.notices(), 1, "the user learns why the file stays");
        assert_eq!(desk.bytes(), bytes);
        assert_eq!(held.count(), 1, "no other file opens");

        desk.finish(&held);
        assert_eq!(fs::read(&target).unwrap(), bytes);
        assert_eq!(desk.bytes(), bytes);
        assert!(!desk.view(HexView::is_changed));
        assert_eq!(desk.input().paths("source"), [target]);
        desk.act(|window, cx| window.clear_notifications(cx));
        desk.cx.update(|cx| cx.remove_global::<Held>());
    }
    let expected = ["data.bin", "first.bin", "other.bin", "second.bin"];
    assert_eq!(names(&folder), expected);
}
