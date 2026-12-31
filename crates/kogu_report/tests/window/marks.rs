//! Texts with colored parts.

use std::ops::Range;

use gpui_kit::{Pixels, Point, TestAppContext, point, px, test::TestEventExt as _};
use kogu_report::ReportEvent;
use kogu_tool::{Clipping, Mark, Marks, Report};
use kogu_ui::long_lines::SEARCH_LINE_LIMIT;

use crate::Desk;

const MARKS: (&str, usize) = ("section", 0);
const HUGE: usize = 20_000_000;
const CONTENT: &str = "From 2026-01 to 2027-02";

fn mark(range: Range<usize>, color: usize, label: &str) -> Mark {
    Mark {
        range,
        color,
        label: label.to_owned(),
    }
}

fn report(content: &str, marks: Vec<Mark>) -> Report {
    Report::new().with(Marks {
        title: "Matches".to_owned(),
        content: content.to_owned(),
        marks,
    })
}

fn dates() -> Report {
    let marks = vec![
        mark(5..12, 0, "Match 1"),
        mark(5..9, 1, "Group 1: year"),
        mark(16..23, 0, "Match 2"),
        mark(16..20, 1, "Group 1: year"),
    ];
    report(CONTENT, marks)
}

#[gpui_kit::test]
fn the_search_in_a_long_line_with_marks_is_in_the_background(cx: &mut TestAppContext) {
    let content = "a\"".repeat(SEARCH_LINE_LIMIT);
    let mut desk = Desk::with(report(&content, vec![mark(0..1, 0, "Match 1")]), cx);
    desk.editor();
    desk.press("cmd-f");
    desk.write("\"");
    assert!(desk.has_text("1 of 50,000"));
    // The text and the marks change together.
    desk.show(dates());
    let editor = desk.editor();
    desk.press("cmd-f");
    let is_open = desk.cx.update(|cx| editor.read(cx).search_session().open);
    assert!(is_open);
}

/// Returns the middle of a character in the first line.
fn place(desk: &mut Desk, character: usize) -> Point<Pixels> {
    let editor = desk.editor();
    let bounds = desk
        .cx
        .update(|cx| editor.read(cx).range_to_bounds(&(character..character + 1)));
    bounds.expect("the character is visible").center()
}

fn point_at(desk: &mut Desk, position: Point<Pixels>) {
    desk.act(|window, cx| window.pointer_move(position, None, cx));
}

#[gpui_kit::test]
fn a_legend_explains_the_colors(cx: &mut TestAppContext) {
    let mut desk = Desk::with(dates(), cx);
    assert!(desk.has_text("23 bytes, 1 line"));
    let texts = desk.texts();
    assert!(texts.iter().any(|text| text == "Match"));
    assert!(texts.iter().any(|text| text == "Group 1: year"));
    desk.show(report(CONTENT, Vec::new()));
    assert!(desk.has_text("No marked parts"));
}

#[gpui_kit::test]
fn the_pointer_shows_the_label_of_a_mark(cx: &mut TestAppContext) {
    let mut desk = Desk::with(dates(), cx);
    let (year, month, text) = (
        place(&mut desk, 17),
        place(&mut desk, 22),
        place(&mut desk, 1),
    );
    assert!(!desk.has_text("Match 2"));
    point_at(&mut desk, year);
    assert!(desk.has_text("Match 2, Group 1: year"));
    point_at(&mut desk, month);
    assert!(desk.has_text("Match 2") && !desk.has_text("Match 2, Group 1"));
    point_at(&mut desk, text);
    assert!(!desk.has_text("Match 2"));
}

#[gpui_kit::test]
fn the_keyboard_shows_the_label_of_a_mark(cx: &mut TestAppContext) {
    let mut desk = Desk::with(dates(), cx);
    let start = place(&mut desk, 0);
    desk.click_at(start);
    point_at(&mut desk, point(px(1.), px(1.)));
    desk.press("home");
    assert!(!desk.has_text("Match 1"));
    for _ in 0..5 {
        desk.press("right");
    }
    assert!(desk.has_text("Match 1, Group 1: year"));
}

#[gpui_kit::test]
fn marks_have_a_copy_a_selection_and_a_use(cx: &mut TestAppContext) {
    let mut desk = Desk::with(dates(), cx);
    desk.click(MARKS, "copy");
    assert_eq!(desk.clipboard().0, CONTENT);
    desk.click(MARKS, "use");
    assert_eq!(desk.events(), [ReportEvent::Use(Clipping::text(CONTENT))]);
    desk.editor();
    desk.press("cmd-a");
    desk.write("X");
    desk.press("cmd-c");
    assert_eq!(desk.clipboard().0, CONTENT);
}

#[gpui_kit::test]
fn new_marks_replace_the_old_marks(cx: &mut TestAppContext) {
    let mut desk = Desk::with(dates(), cx);
    desk.show(report("Only 2026", vec![mark(5..9, 0, "Match 1")]));
    let year = place(&mut desk, 6);
    point_at(&mut desk, year);
    assert!(desk.has_text("Match 1"));
    desk.show(report("Only 2026", vec![mark(5..9, 0, "Match 7")]));
    point_at(&mut desk, year);
    assert!(desk.has_text("Match 7") && !desk.has_text("Match 1"));
}

#[gpui_kit::test]
fn a_huge_text_with_marks_does_not_block_the_window(cx: &mut TestAppContext) {
    let line = "a line with a match and some other words\n";
    let count = HUGE / line.len();
    // The search of a tool stops at a number of matches.
    let marks = (0..100_000).map(|number| {
        let start = number * line.len() + 14;
        mark(start..start + 5, 0, &format!("Match {number}"))
    });
    let report = report(&line.repeat(count), marks.collect());
    Desk::new(cx).scroll_quickly(report, "marks");
}

#[gpui_kit::test]
fn a_huge_line_with_marks_shows_its_start(cx: &mut TestAppContext) {
    let content = "0123456789".repeat(HUGE / 10);
    let marks = (0..HUGE / 1_000).map(|number| {
        let start = number * 1_000 + 995;
        mark(start..start + 10, 0, &format!("Match {number}"))
    });
    let report = report(&content, marks.collect());
    let mut desk = Desk::new(cx);
    let start = std::time::Instant::now();
    desk.show(report);
    desk.act(|_, _| {});
    let time = start.elapsed();
    println!("The first drawings of a huge line with marks needed {time:?}");
    // The drawings need 0.5 s on an M2 Pro, and a runner of GitHub is up to three times slower.
    assert!(time < std::time::Duration::from_secs(3), "{time:?}");
    assert!(desk.has_text("Kogu shows the first 1.00 MB of 20.0 MB."));
    assert!(desk.has_text("20.0 MB, 1 line"));
    desk.click(MARKS, "copy");
    assert!(desk.clipboard().0 == content);
    desk.editor();
    desk.press("cmd-a");
    desk.press("cmd-c");
    assert!(desk.clipboard().0 == content);
    desk.press("cmd-f");
    desk.write("90123");
    assert!(desk.has_text("1 of 1,999,999, 1,900,000 not shown"));
}
