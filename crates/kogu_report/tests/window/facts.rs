//! Names and values.

use gpui_kit::{TestAppContext, test::TestWindowExt as _};
use kogu_report::ReportEvent;
use kogu_tool::{Clipping, Fact, Report, Tone};

use crate::Desk;

const SECRET: &str = "correct horse battery";

fn token() -> Report {
    Report::new().facts(
        "Token",
        vec![
            Fact::new("Algorithm", "HS256"),
            Fact::new("Expires", "2027-01-01")
                .tone(Tone::Good)
                .note("in 1 day"),
            Fact::new("Key", SECRET).secret(),
        ],
    )
}

#[gpui_kit::test]
fn a_row_shows_its_name_its_value_and_its_note(cx: &mut TestAppContext) {
    let mut desk = Desk::with(token(), cx);
    for text in ["Token", "Algorithm", "HS256", "2027-01-01", "in 1 day"] {
        assert!(desk.has_text(text), "{text}");
    }
}

#[gpui_kit::test]
fn a_row_copies_and_uses_its_value(cx: &mut TestAppContext) {
    let mut desk = Desk::with(token(), cx);
    desk.click(("fact", 0), "use");
    assert_eq!(desk.events(), [ReportEvent::Use(Clipping::text("HS256"))]);
    desk.click(("fact", 1), "copy");
    assert_eq!(desk.clipboard(), ("2027-01-01".to_owned(), false));
    assert!(desk.has_text("Copied Expires"));
}

#[gpui_kit::test]
fn the_keyboard_reaches_the_controls_of_a_row(cx: &mut TestAppContext) {
    let mut desk = Desk::with(token(), cx);
    desk.press("tab");
    desk.press("enter");
    assert_eq!(desk.clipboard().0, "HS256");
    desk.press("tab");
    desk.press("space");
    assert_eq!(desk.events().len(), 1);
}

#[gpui_kit::test]
fn a_secret_stays_hidden_until_the_user_asks_for_it(cx: &mut TestAppContext) {
    let mut desk = Desk::with(token(), cx);
    assert!(!desk.has_text(SECRET));
    desk.click(("fact", 2), "copy");
    assert_eq!(desk.clipboard(), (SECRET.to_owned(), true));
    // The message contains only the name.
    assert!(desk.has_text("Copied Key") && !desk.has_text(SECRET));
    desk.click(("fact", 2), "use");
    let clipping = Clipping::Text {
        text: SECRET.to_owned(),
        is_secret: true,
    };
    assert_eq!(desk.events(), [ReportEvent::Use(clipping)]);

    desk.click(("fact", 2), "reveal");
    assert!(desk.has_text(SECRET));
    let labels: Vec<String> = desk
        .elements()
        .iter()
        .filter_map(|element| element.label().map(ToOwned::to_owned))
        .collect();
    assert!(labels.iter().all(|label| !label.contains(SECRET)));
    desk.click(("fact", 2), "reveal");
    assert!(!desk.has_text(SECRET));
}

#[gpui_kit::test]
fn a_revealed_secret_stays_visible_until_the_owner_clears_the_view(cx: &mut TestAppContext) {
    let mut desk = Desk::with(token(), cx);
    desk.click(("fact", 2), "reveal");
    desk.show(token());
    assert!(desk.has_text(SECRET));
    desk.view(|view, _, cx| view.clear(cx));
    desk.show(token());
    assert!(!desk.has_text(SECRET));
}

#[gpui_kit::test]
fn a_new_secret_with_another_name_is_hidden(cx: &mut TestAppContext) {
    let mut desk = Desk::with(token(), cx);
    desk.click(("fact", 2), "reveal");
    let facts = vec![Fact::new("Password", SECRET).secret()];
    desk.show(Report::new().facts("Token", facts));
    assert!(!desk.has_text(SECRET));
}

#[gpui_kit::test]
fn all_values_start_at_the_same_position(cx: &mut TestAppContext) {
    let long = "value ".repeat(200);
    let facts = vec![Fact::new("A", "1"), Fact::new("A long name", long.trim())];
    let mut desk = Desk::with(Report::new().facts("", facts), cx);
    let [first, second] = [0_usize, 1]
        .map(|row| desk.act(|window, _| window.within(("fact", row)).find("value").bounds()));
    assert_eq!(first.left(), second.left());
    assert!(second.size.height > first.size.height * 2.);
    let section = desk.section(0).bounds();
    assert!(second.right() < section.right());
}
