//! Texts, and the search in them.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::{
    App, AppContext as _, Entity, ScrollDelta, TestAppContext, Window,
    component::input::EditorState, point, px, test::TestWindowExt as _,
};
use kogu_report::ReportEvent;
use kogu_tool::{Clipping, Fact, Language, Report, Text};
use kogu_ui::long_lines::SEARCH_LINE_LIMIT;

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
        text: SECRET.into(),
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

/// The limit for the first drawing of a text that the view cuts. The drawing needs 0.5 s on an
/// M2 Pro, and a runner of GitHub is up to three times slower.
const FIRST: Duration = Duration::from_secs(3);
const NOTE: &str = "Kogu shows the first 1.00 MB of 20.0 MB. Copy and Save use the complete text.";

fn huge_line() -> String {
    "0123456789".repeat(HUGE / 10)
}

#[gpui_kit::test]
fn the_first_drawing_of_a_huge_line_is_fast(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    for is_wrapped in [true, false] {
        let report = payload(&huge_line());
        desk.view(|view, window, cx| {
            view.clear(cx);
            view.set_wrap(is_wrapped, window, cx);
        });
        let start = Instant::now();
        desk.show(report);
        desk.act(|_, _| {});
        let time = start.elapsed();
        println!("The first drawings with wrapped lines ({is_wrapped}) needed {time:?}");
        assert!(time < FIRST, "{is_wrapped}: {time:?}");
    }
}

/// Shows a text, and returns the time until the end of the first drawing.
fn first_drawing(content: &str, is_wrapped: bool, cx: &mut TestAppContext) -> Duration {
    let mut desk = Desk::new(cx);
    desk.view(|view, window, cx| view.set_wrap(is_wrapped, window, cx));
    let (view, window) = (desk.view.clone(), desk.window);
    let report = Arc::new(payload(content));
    let draw = |_, window: &mut Window, cx: &mut App| {
        let start = Instant::now();
        view.update(cx, |view, cx| view.show(report, window, cx));
        window.render_frame(cx);
        start.elapsed()
    };
    desk.cx.update_window(window, draw).unwrap()
}

#[gpui_kit::test]
fn the_first_drawing_of_a_text_with_long_lines_is_fast(cx: &mut TestAppContext) {
    /// The drawings need 0.3 s on an M2 Pro, and more than 4 s if the view does not cut the
    /// text. A runner of GitHub is up to three times slower.
    const FAST: Duration = Duration::from_secs(2);
    let line = |length: usize| "0123456789".repeat(length / 10) + "\n";
    let short = "a line with a normal length for a text\n";
    for (name, content) in [
        ("20 lines of 900 KB", line(900_000).repeat(20)),
        ("50 lines of 60 KB", line(60_000).repeat(50)),
        ("60 lines of 50 KB", line(50_000).repeat(60)),
        (
            "one line of 150 KB in 5 MB",
            line(150_000) + &short.repeat(5_000_000 / short.len()),
        ),
    ] {
        for is_wrapped in [true, false] {
            // Other tests can use the processor at the same time.
            let is_fast = (0..3).any(|_| {
                let time = first_drawing(&content, is_wrapped, cx);
                println!("{name}, wrapped {is_wrapped}: {time:?}");
                time < FAST
            });
            assert!(is_fast, "{name}, wrapped {is_wrapped}");
        }
    }
}

#[gpui_kit::test]
fn the_view_cuts_a_text_with_many_long_lines(cx: &mut TestAppContext) {
    let line = "0123456789".repeat(90_000) + "\n";
    let mut desk = Desk::with(payload(&line.repeat(20)), cx);
    assert!(desk.has_text("Kogu shows the first 1.00 MB of 18.0 MB."));
    assert!(desk.has_text("18.0 MB, 20 lines"));
    // One long line does not hide the other lines.
    let short = "a short line\n".repeat(400_000);
    desk.show(payload(&format!("{line}{short}")));
    assert!(!desk.has_text("Kogu shows"));
}

#[gpui_kit::test]
fn the_search_in_a_long_line_is_in_the_background(cx: &mut TestAppContext) {
    let content = "a\"".repeat(SEARCH_LINE_LIMIT);
    let mut desk = Desk::with(payload(&content), cx);
    let editor = desk.editor();
    desk.press("cmd-f");
    desk.write("\"");
    assert!(desk.has_text("1 of 50,000"));
    let is_open = |desk: &mut Desk<'_>, editor: &Entity<EditorState>| {
        desk.cx.update(|cx| editor.read(cx).search_session().open)
    };
    assert!(!is_open(&mut desk, &editor));

    // The editor searches in a text with short lines, and the first search disappears.
    desk.show(payload("a b"));
    assert!(!desk.has_text("1 of 50,000"));
    let editor = desk.editor();
    desk.press("cmd-f");
    assert!(is_open(&mut desk, &editor));
    desk.show(payload(&content));
    let editor = desk.editor();
    assert!(!is_open(&mut desk, &editor));
}

#[gpui_kit::test]
fn the_view_shows_the_start_of_a_huge_line(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    cx.executor().allow_parking();
    let content = huge_line();
    let mut desk = Desk::with(payload(&content), cx);
    assert!(desk.has_text(NOTE));
    assert!(desk.has_text("20.0 MB, 1 line"));
    let editor = desk.editor();
    let length = desk.cx.update(|cx| editor.read(cx).text().len());
    assert_eq!(length, 1_000_000);

    // Each command uses the complete text.
    desk.click(("section", 0), "copy");
    assert!(desk.clipboard().0 == content);
    desk.click(("section", 0), "use");
    assert!(desk.events() == [ReportEvent::Use(Clipping::text(content.clone()))]);
    let path = folder.path().join("payload.json");
    desk.click(("section", 0), "save");
    desk.cx.simulate_new_path_selection(|_| Some(path.clone()));
    desk.act(|_, _| {});
    assert!(std::fs::read_to_string(&path).unwrap() == content);

    // The user selects all visible characters to copy the text.
    desk.cx
        .write_to_clipboard(gpui_kit::ClipboardItem::new_string(String::new()));
    desk.act(|window, cx| window.click("text", cx));
    desk.press("cmd-a");
    desk.press("cmd-c");
    assert!(desk.clipboard().0 == content);
    // A part of the text stays a part.
    desk.press("cmd-up");
    desk.press("shift-right");
    desk.press("cmd-c");
    assert_eq!(desk.clipboard().0, "0");

    desk.show(payload("{}"));
    assert!(!desk.has_text("Kogu shows"));
}

#[gpui_kit::test]
fn the_view_does_not_cut_a_character_and_a_text_with_short_lines(cx: &mut TestAppContext) {
    // A character needs three bytes, and 1,000,000 is not a multiple of three.
    let content = "\u{3042}".repeat(400_000);
    let mut desk = Desk::with(payload(&content), cx);
    assert!(desk.has_text("Kogu shows the first 1.00 MB of 1.20 MB."));
    let editor = desk.editor();
    let length = desk.cx.update(|cx| editor.read(cx).text().len());
    assert_eq!(length, 999_999);

    desk.show(payload(&"0".repeat(1_000_000)));
    assert!(
        !desk.has_text("Kogu shows"),
        "the line has the greatest length"
    );
    desk.show(payload(&"a short line\n".repeat(100_000)));
    assert!(!desk.has_text("Kogu shows"));
}

#[gpui_kit::test]
fn the_search_counts_the_matches_after_the_visible_part(cx: &mut TestAppContext) {
    let mut content = "0".repeat(3_000_000);
    for start in [10, 500, 999_998, 2_000_000] {
        content.replace_range(start..start + 4, "Echo");
    }
    content.replace_range(2_500_000..2_500_005, "Delta");
    let mut desk = Desk::with(payload(&content), cx);
    desk.act(|window, cx| window.click("text", cx));
    desk.press("cmd-f");
    desk.write("echo");
    // The end of the visible part cuts the third match.
    assert!(desk.has_text("1 of 4, 2 not shown"));
    desk.press("enter");
    assert!(desk.has_text("2 of 4, 2 not shown"));
    desk.press("enter");
    assert!(desk.has_text("1 of 4, 2 not shown"));
    desk.press("cmd-a");
    desk.write("delta");
    assert!(desk.has_text("1 match, not shown"));
    let is_disabled = desk.act(|window, _| window.find("next").disabled());
    assert_eq!(is_disabled, Some(true));
    // A copy in the field of the search does not copy the text.
    desk.press("cmd-a");
    desk.press("cmd-c");
    assert_eq!(desk.clipboard().0, "delta");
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
