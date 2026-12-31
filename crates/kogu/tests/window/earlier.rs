//! A result that belongs to other values than the present ones.

use std::{fs, path::PathBuf};

use kogu::work::Held;
use kogu_report::ReportEvent;
use kogu_tool::{Part, Report, Trigger};
use tempfile::TempDir;

use super::*;

/// The SHA-256 hash of `abc`, from FIPS 180-2.
const HASH_OF_ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

impl<'a> Desk<'a> {
    fn real(cx: &'a mut TestAppContext) -> Self {
        Self::with(kogu::tools(), Values::default(), cx)
    }

    /// Returns the first message of the result.
    fn note(&mut self) -> Option<String> {
        self.result(first_note).flatten()
    }

    /// Returns whether the page shows that the result belongs to earlier values.
    fn is_earlier(&mut self) -> bool {
        let page = self.page();
        let is_outdated = self.cx.update(|cx| page.read(cx).is_outdated());
        assert_eq!(self.has("earlier"), is_outdated);
        is_outdated
    }
}

fn first_note(report: &Report) -> Option<String> {
    report.parts.iter().find_map(|part| match part {
        Part::Note(note) => Some(note.text.clone()),
        _ => None,
    })
}

fn file(folder: &TempDir, name: &str, text: &str) -> PathBuf {
    let path = folder.path().join(name);
    fs::write(&path, text).unwrap();
    path
}

#[gpui_kit::test]
fn a_dropped_file_never_gets_the_result_of_a_text(cx: &mut TestAppContext) {
    let mut desk = Desk::real(cx);
    let folder = TempDir::new().unwrap();
    desk.open("hash");
    desk.fill("source", "abc");
    desk.fill("expected", HASH_OF_ABC);
    let correct = "The SHA-256 hash is correct.";
    assert_eq!(desk.note().as_deref(), Some(correct));

    // The calculation for a file needs a click.
    desk.fill("source", vec![file(&folder, "other", "other")]);
    assert_eq!(desk.outcome(), Outcome::Nothing);
    assert_eq!(desk.note(), None);
    desk.fill("source", vec![file(&folder, "same", "abc")]);
    desk.click("run");
    assert_eq!(desk.note().as_deref(), Some(correct));
    assert!(!desk.is_earlier());

    desk.fill("source", vec![folder.path().join("other")]);
    assert_eq!(desk.note().as_deref(), Some(correct), "the result stays");
    assert!(desk.is_earlier());
    desk.click("run-changed");
    assert_ne!(desk.note().as_deref(), Some(correct));
    assert!(!desk.is_earlier());
}

#[gpui_kit::test]
fn a_dropped_file_cancels_the_run_for_a_text(cx: &mut TestAppContext) {
    let mut desk = Desk::real(cx);
    let folder = TempDir::new().unwrap();
    let path = file(&folder, "file", "other");
    desk.open("hash");
    // The first run did not start, and the second one already runs.
    for delay in [Duration::ZERO, DELAY] {
        desk.press("shift-cmd-backspace");
        let held = desk.cx.update(Held::install);
        desk.change("source", "abc");
        desk.wait(delay);
        desk.change("source", vec![path.clone()]);
        desk.wait(DELAY);
        while held.run_next() {}
        desk.wait(DELAY);
        assert_eq!(desk.outcome(), Outcome::Nothing);
    }
}

#[gpui_kit::test]
fn a_changed_password_marks_the_result(cx: &mut TestAppContext) {
    let mut desk = Desk::real(cx);
    desk.open("password-hash");
    let page = desk.page();
    desk.act(|window, cx| page.update(cx, |page, cx| page.set_mode("check", window, cx)));
    desk.press("alt-cmd-e");
    desk.click("run");
    let correct = "The password is correct.";
    assert_eq!(desk.note().as_deref(), Some(correct));
    assert!(!desk.is_earlier());

    let password = desk.input().text("source").to_owned();
    desk.fill("source", "another password");
    assert_eq!(desk.note().as_deref(), Some(correct));
    assert!(desk.is_earlier());
    let label = desk.start(|window, _| window.find("earlier").label().map(str::to_owned));
    assert_eq!(
        label.as_deref(),
        Some("The result belongs to earlier values.")
    );
    let trigger = desk.cx.update(|cx| page.read(cx).trigger());
    assert_eq!(trigger, Trigger::Request { label: "Check" });
    // The old values are the present ones again.
    desk.fill("source", password);
    assert!(!desk.is_earlier());

    desk.fill("source", "another password");
    desk.click("run-changed");
    assert_eq!(desk.note().as_deref(), Some("The password is wrong."));
    assert!(!desk.is_earlier());
}

#[gpui_kit::test]
fn a_problem_also_belongs_to_its_values(cx: &mut TestAppContext) {
    let mut desk = Desk::real(cx);
    desk.open("password-hash");
    let page = desk.page();
    desk.act(|window, cx| page.update(cx, |page, cx| page.set_mode("check", window, cx)));
    desk.fill("source", "password");
    desk.fill("hash", "no hash");
    desk.click("run");
    assert!(matches!(desk.outcome(), Outcome::Problem(_)));
    assert!(!desk.is_earlier());
    desk.fill("hash", "another text");
    assert!(desk.has("problem") && desk.is_earlier());
    desk.fill("hash", "no hash");
    assert!(desk.has("problem") && !desk.is_earlier());
}

#[gpui_kit::test]
fn a_field_that_disappears_changes_the_values(cx: &mut TestAppContext) {
    let mut desk = Desk::real(cx);
    // The tool rejects the command before it contacts a server.
    desk.set_clipboard("curl --cert a.pem https://api.example.com/users");
    desk.press("shift-cmd-v");
    desk.press("enter");
    assert_eq!(desk.tool(), Some("http"));
    assert_eq!(desk.input().text("unsupported"), "--cert");
    desk.click("run");
    assert!(desk.has("problem") && !desk.is_earlier());

    desk.fill("unsupported", "");
    let page = desk.page();
    let has_field = desk.cx.update(|cx| {
        let form = page.read(cx).form().read(cx);
        form.fields().iter().any(|field| field.id == "unsupported")
    });
    assert!(!has_field, "an empty field has no use");
    assert!(desk.has("problem") && desk.is_earlier());
}

#[gpui_kit::test]
fn a_result_that_arrives_after_a_change_has_the_mark(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("lookup");
    desk.press("alt-cmd-e");
    let held = desk.cx.update(Held::install);
    desk.click("run");
    desk.fill("name", "example.org");
    assert!(held.run_next());
    desk.wait(DELAY);
    assert_eq!(desk.fact("Name").as_deref(), Some("example.com"));
    assert!(desk.is_earlier());
}

#[gpui_kit::test]
fn a_live_tool_needs_no_mark(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("letters");
    desk.fill("source", "ruler");
    desk.change("source", "rulers");
    assert!(!desk.is_earlier(), "the next result arrives soon");
}

#[gpui_kit::test]
fn an_earlier_list_moves_no_file(cx: &mut TestAppContext) {
    let mut desk = Desk::real(cx);
    let folder = TempDir::new().unwrap();
    // The search ignores smaller files.
    let content = "x".repeat(4_096);
    let copy = file(&folder, "a", &content);
    file(&folder, "b", &content);
    desk.open("duplicates");
    desk.fill("source", vec![folder.path().to_path_buf()]);
    desk.click("run");
    assert!(matches!(desk.outcome(), Outcome::Report(_)));
    let page = desk.page();
    let ask = |desk: &mut Desk<'_>| {
        let paths = vec![copy.clone()];
        desk.act(|_, cx| {
            let report = page.read(cx).report().clone();
            report.update(cx, |_, cx| cx.emit(ReportEvent::Trash(paths)));
        });
        desk.has_dialog()
    };
    assert!(ask(&mut desk));
    desk.click("cancel");

    assert_eq!(desk.input().choice("keeps"), "oldest");
    desk.fill("keeps", Value::Choice("newest"));
    assert!(desk.is_earlier());
    assert_eq!(desk.notices(), 0);
    assert!(!ask(&mut desk), "the list belongs to the earlier choice");
    assert_eq!(desk.notices(), 1, "the user learns why nothing happens");
    desk.fill("keeps", Value::Choice("oldest"));
    assert!(!desk.is_earlier());
    assert!(ask(&mut desk));
}
