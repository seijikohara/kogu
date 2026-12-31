//! Texts, and the search in them.

use std::time::{Duration, Instant};

use gpui_kit::{ScrollDelta, TestAppContext, point, px, test::TestWindowExt as _};
use kogu_report::ReportEvent;
use kogu_tool::{Clipping, Fact, Language, Report, Text};

use crate::Desk;

const SECRET: &str = "-----BEGIN KEY-----\nMC4CAQAw";
/// The size of a very large text in bytes.
const HUGE: usize = 20_000_000;
/// The number of measured scroll steps.
const STEPS: u32 = 10;
/// A step draws the window before the event, after it, and at its end.
const DRAWINGS: u32 = 3;
/// The limit for a drawing without the optimizations of a release, on a busy computer. The
/// first drawing, which reads the complete text, needs several times more.
const SLOW: Duration = Duration::from_millis(250);

fn payload(content: &str) -> Report {
    Report::new().with(Text::new("Payload", content, Language::Json, "payload"))
}

fn key() -> Report {
    Report::new().with(Text::new("Key", SECRET, Language::Plain, "key").secret())
}

#[gpui_kit::test]
fn a_text_has_a_title_a_size_and_an_editor(cx: &mut TestAppContext) {
    let mut desk = Desk::with(payload("{\n  \"a\": 1\n}\n"), cx);
    assert!(desk.has_text("13 bytes, 3 lines"));
    // VoiceOver reads the text as the value of the editor.
    assert!(desk.has_text("\"a\": 1"));
}

#[gpui_kit::test]
fn a_text_has_a_copy_a_file_and_a_use(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let folder = tempfile::tempdir().unwrap();
    let mut desk = Desk::with(payload("{}"), cx);
    desk.click(("section", 0), "use");
    assert_eq!(desk.events(), [ReportEvent::Use(Clipping::text("{}"))]);
    desk.click(("section", 0), "save");
    let path = folder.path().to_owned();
    desk.cx
        .simulate_new_path_selection(|_| Some(path.join("payload.json")));
    desk.act(|_, _| {});
    let content = std::fs::read_to_string(folder.path().join("payload.json"));
    assert_eq!(content.unwrap(), "{}");
    desk.act(|_, _| {});
    desk.view(|view, window, cx| view.copy_first(window, cx));
    assert_eq!(desk.clipboard(), ("{}".to_owned(), false));
}

#[gpui_kit::test]
fn the_user_selects_and_copies_but_does_not_change_a_text(cx: &mut TestAppContext) {
    let mut desk = Desk::with(payload("one two"), cx);
    desk.act(|window, cx| window.click("text", cx));
    desk.write("X");
    desk.press("cmd-a");
    desk.press("cmd-c");
    assert_eq!(desk.clipboard(), ("one two".to_owned(), false));
}

#[gpui_kit::test]
fn a_secret_text_stays_hidden_until_the_user_asks_for_it(cx: &mut TestAppContext) {
    let mut desk = Desk::with(key(), cx);
    assert!(!desk.has_text("BEGIN") && !desk.has_text("bytes"));
    desk.click(("section", 0), "use");
    let clipping = Clipping::Text {
        text: SECRET.to_owned(),
        is_secret: true,
    };
    assert_eq!(desk.events(), [ReportEvent::Use(clipping)]);
    desk.click(("section", 0), "copy");
    assert_eq!(desk.clipboard(), (SECRET.to_owned(), true));
    assert!(desk.has_text("Copied Key") && !desk.has_text("BEGIN"));

    desk.act(|_, _| {});
    desk.act(|_, _| {});
    desk.click(("section", 0), "reveal");
    assert!(desk.has_text("BEGIN"));
    // The selection is also a secret.
    desk.act(|window, cx| window.click("text", cx));
    desk.press("cmd-a");
    desk.press("cmd-c");
    assert_eq!(desk.clipboard(), (SECRET.to_owned(), true));

    desk.show(key());
    assert!(desk.has_text("BEGIN"));
    desk.view(|view, _, cx| view.clear(cx));
    desk.show(key());
    assert!(!desk.has_text("BEGIN"));
}

#[gpui_kit::test]
fn a_text_that_becomes_a_secret_disappears(cx: &mut TestAppContext) {
    let text = Text::new("Key", SECRET, Language::Plain, "key");
    let mut desk = Desk::with(Report::new().with(text), cx);
    assert!(desk.has_text("BEGIN"));
    desk.show(key());
    assert!(!desk.has_text("BEGIN"));
}

#[gpui_kit::test]
fn a_new_text_keeps_the_position(cx: &mut TestAppContext) {
    let report = |end: &str| {
        let lines: String = (0..500).map(|line| format!("line {line}\n")).collect();
        payload(&(lines + end))
    };
    let mut desk = Desk::with(report("a"), cx);
    let bottom = |desk: &mut Desk<'_>| {
        desk.act(|window, cx| {
            let delta = ScrollDelta::Pixels(point(px(0.), px(-2_000.)));
            window.scroll("text", delta, cx);
        });
    };
    bottom(&mut desk);
    let position = |desk: &mut Desk<'_>| {
        let editor = desk.editor();
        desk.cx.update(|cx| editor.read(cx).scroll_offset().y)
    };
    let before = position(&mut desk);
    assert!(before < px(-1_000.));
    desk.show(report("b"));
    assert_eq!(position(&mut desk), before);
    desk.view(|view, _, cx| view.clear(cx));
    desk.show(report("b"));
    assert_eq!(position(&mut desk), px(0.));
}

#[gpui_kit::test]
fn the_search_of_a_small_text_is_in_the_editor(cx: &mut TestAppContext) {
    let mut desk = Desk::with(payload("one two one"), cx);
    let editor = desk.editor();
    desk.press("cmd-f");
    desk.write("one");
    assert!(desk.act(|window, _| window.try_find("find").is_none()));
    let matches = desk
        .cx
        .update(|cx| editor.read(cx).search_session().matcher.len());
    assert_eq!(matches, 2);
}

#[gpui_kit::test]
fn the_search_of_a_large_text_selects_the_matches(cx: &mut TestAppContext) {
    let content = "some line of a text\n".repeat(60_000) + "Needle, needle";
    let mut desk = Desk::with(payload(&content), cx);
    desk.act(|window, cx| window.click("text", cx));
    desk.press("cmd-f");
    desk.write("needle");
    assert!(desk.has_text("1 of 2"));
    desk.press("enter");
    assert!(desk.has_text("2 of 2"));
    desk.press("enter");
    assert!(desk.has_text("1 of 2"));
    desk.press("shift-enter");
    assert!(desk.has_text("2 of 2"));
    desk.write("x");
    assert!(desk.has_text("No matches"));
    desk.press("escape");
    assert!(!desk.has_text("No matches"));
    // The editor has the focus again.
    desk.press("cmd-c");
    assert_eq!(desk.clipboard().0, "needle");
}

/// Shows a text, scrolls in it, and returns the time of one drawing.
fn scroll_through(content: &str, cx: &mut TestAppContext) -> Duration {
    let start = Instant::now();
    let mut desk = Desk::with(payload(content), cx);
    desk.act(|_, _| {});
    println!("The first drawings needed {:?}", start.elapsed());
    let start = Instant::now();
    for _ in 0..STEPS {
        let delta = ScrollDelta::Pixels(point(px(0.), px(-3_000.)));
        desk.act(|window, cx| window.scroll("text", delta, cx));
    }
    start.elapsed() / STEPS / DRAWINGS
}

#[gpui_kit::test]
fn a_huge_text_does_not_block_the_window(cx: &mut TestAppContext) {
    let line = "a line with a normal length for a text\n";
    let time = scroll_through(&line.repeat(HUGE / line.len()), cx);
    println!("A drawing needed {time:?}");
    assert!(time < SLOW, "{time:?}");
}

#[gpui_kit::test]
fn a_huge_line_does_not_block_the_window(cx: &mut TestAppContext) {
    let time = scroll_through(&"0123456789".repeat(HUGE / 10), cx);
    println!("A drawing needed {time:?}");
    assert!(time < SLOW, "{time:?}");
}

#[gpui_kit::test]
fn the_tab_key_leaves_the_editor(cx: &mut TestAppContext) {
    let report = payload("one").facts("Facts", vec![Fact::new("Name", "value")]);
    let mut desk = Desk::with(report, cx);
    desk.act(|window, cx| window.click("text", cx));
    desk.press("tab");
    desk.press("enter");
    assert_eq!(desk.clipboard().0, "value");
}
