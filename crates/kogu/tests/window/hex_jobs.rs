//! The hex editor while it opens or saves a file.

use std::{fs, path::Path};

use gpui_kit::{TestAppContext, component::WindowExt as _, test::TestWindowExt as _};
use kogu::{ui::hex::HexView, work::Held};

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
