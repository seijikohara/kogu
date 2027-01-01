//! Comparisons of two texts.

use std::ops::Range;

use gpui_kit::{Modifiers, TestAppContext, px, test::TestEventExt as _, test::TestWindowExt as _};
use kogu_tool::{Diff, DiffLine, DiffRow, Report};

use crate::Desk;

const DIFF: (&str, usize) = ("section", 0);
const HUGE: usize = 100_000;

fn line(number: usize, text: &str, change: Option<Range<usize>>) -> Option<DiffLine> {
    Some(DiffLine {
        number,
        text: text.to_owned(),
        changes: change.into_iter().collect(),
    })
}

fn equal(number: usize) -> DiffRow {
    let text = format!("line {number}");
    DiffRow {
        left: line(number, &text, None),
        right: line(number, &text, None),
        is_equal: true,
    }
}

fn changed(number: usize) -> DiffRow {
    DiffRow {
        left: line(number, "a red lantern", Some(2..5)),
        right: line(number, "a blue lantern", Some(2..6)),
        is_equal: false,
    }
}

fn report(rows: Vec<DiffRow>) -> Report {
    Report::new().with(Diff {
        left: "Original".to_owned(),
        right: "Changed".to_owned(),
        rows,
    })
}

/// Creates 40 rows with changes in the rows 20 and 30.
fn two_changes() -> Report {
    let row = |number| match number {
        20 | 30 => changed(number),
        _ => equal(number),
    };
    report((1..=40).map(row).collect())
}

/// Returns the first visible place.
fn first_place(desk: &mut Desk) -> String {
    let elements = desk.elements();
    let is_row = |element: &&gpui_kit::test::ElementSnapshot| {
        element.role() == Some(gpui_kit::Role::ListItem)
    };
    let first = elements.iter().find(is_row).expect("a row is visible");
    first.label().unwrap_or_default().to_owned()
}

#[gpui_kit::test]
fn a_comparison_has_two_sides_with_numbers_and_signs(cx: &mut TestAppContext) {
    let added = DiffRow {
        left: None,
        right: line(3, "new", None),
        is_equal: false,
    };
    let mut desk = Desk::with(report(vec![equal(1), changed(2), added, equal(4)]), cx);
    let texts = desk.texts();
    for text in [
        "Original",
        "Changed",
        "a red lantern",
        "a blue lantern",
        "+",
        "-",
        "1 change",
    ] {
        assert!(texts.iter().any(|other| other == text), "{text}");
    }
    assert!(desk.has_label("2: a red lantern, changed to 2: a blue lantern"));
    assert!(desk.has_label("Added 3: new"));
    // Both sides have the same width.
    let (left, right) = desk.act(|window, _| {
        let row = window.within(("place", 1_usize));
        (row.find("left").bounds(), row.find("right").bounds())
    });
    assert!((left.size.width - right.size.width).abs() <= px(1.));
    assert_eq!(left.top(), right.top());
}

#[gpui_kit::test]
fn an_ignored_blank_line_is_no_change(cx: &mut TestAppContext) {
    let blank = DiffRow {
        left: line(2, "", None),
        right: None,
        is_equal: true,
    };
    let mut desk = Desk::with(report(vec![equal(1), blank]), cx);
    assert!(desk.has_text("No changes"));
    assert!(!desk.texts().iter().any(|text| text == "-"));
    desk.show(report(Vec::new()));
    assert!(desk.has_text("Both texts are empty"));
}

#[gpui_kit::test]
fn equal_lines_hide_behind_a_row(cx: &mut TestAppContext) {
    let mut desk = Desk::with(two_changes(), cx);
    assert!(desk.has_label("1: line 1"));
    desk.click(DIFF, "only-changes");
    assert!(!desk.has_label("1: line 1"));
    assert!(desk.has_text("16 equal lines"));
    assert!(desk.has_label("17: line 17") && desk.has_label("23: line 23"));
    assert!(!desk.has_label("24: line 24"));
    // A new result with the same shape keeps the choice.
    desk.show(two_changes());
    assert!(desk.has_text("16 equal lines"));
    desk.act(|window, cx| window.click(("place", 0_usize), cx));
    assert!(desk.has_label("1: line 1") && !desk.has_text("16 equal lines"));
    desk.click(DIFF, "only-changes");
    assert!(desk.has_label("24: line 24"));
}

#[gpui_kit::test]
fn the_user_moves_between_the_changes(cx: &mut TestAppContext) {
    let row = |number| {
        if number % 100 == 0 {
            changed(number)
        } else {
            equal(number)
        }
    };
    let mut desk = Desk::with(report((1..=950).map(row).collect()), cx);
    assert!(desk.has_text("9 changes"));
    desk.click(DIFF, "next-change");
    assert!(desk.has_text("Change 1 of 9"));
    assert_eq!(first_place(&mut desk), "97: line 97");
    desk.click(DIFF, "next-change");
    assert!(desk.has_text("Change 2 of 9"));
    desk.click(DIFF, "previous-change");
    desk.click(DIFF, "previous-change");
    assert!(desk.has_text("Change 9 of 9"));
    // The return key moves in the focused rows.
    desk.act(|window, cx| window.click("diff", cx));
    desk.press("enter");
    assert!(desk.has_text("Change 1 of 9"));
    desk.press("shift-enter");
    assert!(desk.has_text("Change 9 of 9"));
    desk.press("home");
    assert_eq!(first_place(&mut desk), "1: line 1");
    desk.press("down");
    assert_eq!(first_place(&mut desk), "2: line 2");
}

#[gpui_kit::test]
fn a_long_line_continues_or_moves_sideways(cx: &mut TestAppContext) {
    let long = format!("start{}end", "0123456789".repeat(90));
    let row = DiffRow {
        left: line(1, &long, None),
        right: line(1, "short", None),
        is_equal: false,
    };
    let mut desk = Desk::with(report(vec![row, equal(2)]), cx);
    let is_drawn = |desk: &mut Desk, part: &str| {
        let texts = desk.act(|window, _| gpui_kit::base::test_support::texts(window));
        texts.iter().any(|text| text.text().contains(part))
    };
    assert!(is_drawn(&mut desk, "end"));
    let count = |desk: &mut Desk| desk.act(|window, _| window.find_all(("place", 1_usize)).len());
    assert_eq!(count(&mut desk), 1);
    let lines = desk.section(0).bounds();
    desk.view(|view, window, cx| view.set_wrap(false, window, cx));
    // The second place is the second row again.
    assert!(desk.act(|window, _| window.try_find(("place", 2_usize)).is_none()));
    desk.act(|window, cx| {
        let position = lines.center();
        window.pointer_move(position, None, cx);
        window.change_modifiers(Modifiers::none(), cx);
    });
    let left = |desk: &mut Desk| {
        let texts = desk.act(|window, _| gpui_kit::base::test_support::texts(window));
        let text = texts.iter().find(|text| text.text().starts_with("start"));
        text.map(|text| text.bounds().left())
    };
    let before = left(&mut desk).unwrap();
    desk.act(|window, cx| window.click("diff", cx));
    desk.press("right");
    assert!(left(&mut desk).unwrap() < before);
    desk.press("left");
    assert_eq!(left(&mut desk).unwrap(), before);
}

#[gpui_kit::test]
fn voiceover_reads_each_part_of_a_long_line(cx: &mut TestAppContext) {
    let start = "0123456789".repeat(90);
    let row = DiffRow {
        left: line(1, &format!("{start}red"), None),
        right: line(1, &format!("{start}blue"), None),
        is_equal: false,
    };
    let mut desk = Desk::with(report(vec![row, equal(2)]), cx);
    let first = first_place(&mut desk);
    assert!(first.starts_with("1: 0123456789"), "{first}");
    assert!(first.contains(", changed to 1: 0123456789"), "{first}");
    let elements = desk.elements();
    let mut labels = elements.iter().filter_map(|element| element.label());
    assert!(labels.any(|label| label.contains("red, changed to ") && label.ends_with("blue")));
}

#[gpui_kit::test]
fn a_huge_comparison_does_not_block_the_window(cx: &mut TestAppContext) {
    let row = |number: usize| {
        if number.is_multiple_of(50) {
            changed(number)
        } else {
            equal(number)
        }
    };
    let mut desk = Desk::new(cx);
    desk.scroll_quickly(report((1..=HUGE).map(row).collect()), "diff");
    assert_ne!(first_place(&mut desk), "1: line 1");
    desk.click(DIFF, "only-changes");
    assert!(desk.has_text("equal lines"));
}

#[gpui_kit::test]
fn a_huge_line_does_not_block_the_comparison(cx: &mut TestAppContext) {
    let text = "0123456789".repeat(HUGE);
    let row = DiffRow {
        left: line(1, &text, None),
        right: line(1, &text, None),
        is_equal: true,
    };
    let mut desk = Desk::new(cx);
    desk.scroll_quickly(report(vec![row]), "diff");
    desk.view(|view, window, cx| view.set_wrap(false, window, cx));
    desk.act(|_, _| {});
}
