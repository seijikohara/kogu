//! The positions and the heights of the parts, and the commands of the whole view.

use gpui_kit::{TestAppContext, px, test::TestWindowExt as _};
use kogu_tool::{Fact, Language, Report, Text, Tone};

use crate::Desk;

fn lines(count: usize) -> String {
    (1..=count)
        .map(|line| format!("line {line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn text(title: &str, content: impl Into<String>) -> Text {
    Text::new(title, content, Language::Plain, "text")
}

#[gpui_kit::test]
fn the_only_large_part_uses_the_remaining_height(cx: &mut TestAppContext) {
    let report = Report::new()
        .note(Tone::Good, "Valid.")
        .with(text("Payload", "{}"));
    let mut desk = Desk::with(report, cx);
    let (note, text) = (desk.section(0).bounds(), desk.section(1).bounds());
    let view = desk.act(|window, _| window.find("report").bounds());
    assert_eq!(note.bottom(), text.top());
    assert_eq!(text.bottom(), view.bottom());
    // The view of the part fills the section, and not only the area around it.
    let content = desk.act(|window, _| window.find("text").bounds());
    assert_eq!(content.bottom(), view.bottom());
    assert!(!desk.has_label("Expand to the window"));
}

#[gpui_kit::test]
fn several_large_parts_have_the_height_of_their_content(cx: &mut TestAppContext) {
    let report = Report::new()
        .with(text("Short", "one"))
        .with(text("Long", lines(500)));
    let mut desk = Desk::with(report, cx);
    let height = |desk: &mut Desk<'_>, index: usize| {
        let body = desk.act(|window, _| window.within(("section", index)).find("body"));
        body.bounds().size.height
    };
    assert!(height(&mut desk, 0) < px(100.));
    assert_eq!(height(&mut desk, 1), px(420.));
}

#[gpui_kit::test]
fn a_high_part_expands_to_the_window(cx: &mut TestAppContext) {
    let report = Report::new()
        .with(text("Short", "one"))
        .with(text("Long", lines(500)));
    let mut desk = Desk::with(report.clone(), cx);
    let is_expanded = |desk: &mut Desk<'_>| {
        desk.act(|window, _| window.try_find(("expanded", 1_usize)).is_some())
    };
    desk.click(("section", 1), "expand");
    let window = desk.act(|window, _| window.viewport_size());
    let expanded = desk.act(|window, _| window.find(("expanded", 1_usize)).bounds());
    assert!(expanded.size.height > window.height - px(80.));
    assert!(expanded.size.width > window.width - px(80.));
    desk.press("escape");
    assert!(!is_expanded(&mut desk));

    // A result with another shape has another part at the position.
    desk.click(("section", 1), "expand");
    assert!(is_expanded(&mut desk));
    desk.show(report);
    assert!(is_expanded(&mut desk));
    desk.show(Report::new().note(Tone::Bad, "Wrong."));
    assert!(!is_expanded(&mut desk));
}

#[gpui_kit::test]
fn the_position_stays_for_a_result_with_the_same_shape(cx: &mut TestAppContext) {
    let report = |value: &str| {
        let facts = (0..100).map(|row| Fact::new(format!("Name {row}"), value));
        Report::new().facts("Facts", facts.collect())
    };
    let mut desk = Desk::with(report("1"), cx);
    let scroll = |desk: &mut Desk<'_>| {
        desk.act(|window, cx| {
            let delta = gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(-300.)));
            window.scroll("report", delta, cx);
        });
    };
    scroll(&mut desk);
    assert_eq!(desk.section(0).bounds().top(), px(-300.));
    desk.show(report("2"));
    assert_eq!(desk.section(0).bounds().top(), px(-300.));
    desk.view(|view, _, cx| view.clear(cx));
    desk.show(report("2"));
    assert_eq!(desk.section(0).bounds().top(), px(0.));
}

#[gpui_kit::test]
fn the_first_text_or_the_first_fact_is_the_result(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let copy = |desk: &mut Desk<'_>| desk.view(|view, window, cx| view.copy_first(window, cx));
    assert!(!copy(&mut desk));
    desk.show(Report::new().note(Tone::Good, "Valid."));
    assert!(!copy(&mut desk));

    let facts = vec![Fact::new("Name", "value"), Fact::new("Other", "2")];
    desk.show(Report::new().facts("Facts", facts.clone()));
    assert!(copy(&mut desk));
    assert_eq!(desk.clipboard(), ("value".to_owned(), false));

    let report = Report::new()
        .facts("Facts", facts)
        .with(text("Key", "s3cret").secret())
        .with(text("Other", "text"));
    desk.show(report);
    assert!(copy(&mut desk));
    assert_eq!(desk.clipboard(), ("s3cret".to_owned(), true));
    assert!(desk.has_text("Copied Key") && !desk.has_text("s3cret"));

    desk.show(Report::new().with(text("Empty", "")));
    assert!(!copy(&mut desk));
}
