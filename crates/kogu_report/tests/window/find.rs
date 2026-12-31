//! The command that finds something in the result.

use gpui_kit::{
    TestAppContext, px,
    test::{TestQueryExt as _, TestWindowExt as _},
};
use kogu_tool::{Column, Fact, Language, Mark, Marks, Report, Table, Text, Tone};

use crate::Desk;

fn table(title: &str, count: usize) -> Table {
    Table {
        title: title.to_owned(),
        columns: vec![Column::new("Name")],
        rows: (0..count)
            .map(|row| vec![format!("row {row}").into()])
            .collect(),
    }
}

fn text(title: &str, content: &str) -> Text {
    Text::new(title, content, Language::Plain, "text")
}

fn marks(content: String) -> Marks {
    let mark = Mark {
        range: 0..3,
        color: 0,
        label: "Match 1".to_owned(),
    };
    Marks {
        title: "Matches".to_owned(),
        content,
        marks: vec![mark],
    }
}

impl Desk<'_> {
    /// Runs the command, and returns whether the result had something to search in.
    fn find(&mut self) -> bool {
        let is_possible = self.view(|view, _, cx| view.can_find(cx));
        let has_found = self.view(|view, window, cx| view.find(window, cx));
        assert_eq!(is_possible, has_found);
        has_found
    }

    /// Returns the label of the control with the focus.
    fn focused_label(&mut self) -> Option<String> {
        let elements = self.elements();
        let mut focused = elements.iter().filter(|it| it.focused() == Some(true));
        focused.find_map(|element| element.label().map(ToOwned::to_owned))
    }
}

#[gpui_kit::test]
fn the_filter_of_a_table_is_before_the_search_of_a_text(cx: &mut TestAppContext) {
    let report = Report::new()
        .with(text("Text", "row 1"))
        .with(table("Rows", 30))
        .with(table("Others", 30));
    let mut desk = Desk::with(report, cx);
    assert!(desk.find());
    assert_eq!(desk.focused_label().as_deref(), Some("Filter Rows"));
    desk.write("row 12");
    assert!(desk.has_text("1 of 30 rows"));
    // The command selects the previous filter, so a new one replaces it.
    assert!(desk.find());
    desk.write("row 2");
    assert!(desk.has_text("11 of 30 rows"));
}

#[gpui_kit::test]
fn a_short_table_shows_its_filter_on_request(cx: &mut TestAppContext) {
    let mut desk = Desk::with(Report::new().with(table("Rows", 3)), cx);
    assert!(!desk.has_label("Filter Rows"));
    assert!(desk.find());
    assert_eq!(desk.focused_label().as_deref(), Some("Filter Rows"));
    desk.write("2");
    assert!(desk.has_text("1 of 3 rows"));
}

#[gpui_kit::test]
fn the_search_opens_in_the_first_visible_text(cx: &mut TestAppContext) {
    let report = Report::new()
        .facts("Facts", vec![Fact::new("Name", "one")])
        .with(table("Rows", 0))
        .with(text("Key", "one").secret())
        .with(text("Payload", "one two one"));
    let mut desk = Desk::with(report, cx);
    assert!(desk.find());
    desk.write("one");
    // The search of the editor shows the number of the matches.
    assert!(
        desk.has_text("1/2") || desk.has_text("1 of 2"),
        "{:?}",
        desk.texts()
    );
    assert!(!desk.has_label("Filter Rows"));
}

#[gpui_kit::test]
fn the_search_opens_in_a_large_text_and_in_large_marks(cx: &mut TestAppContext) {
    let content = "some line of a text\n".repeat(60_000) + "Needle, needle";
    let mut desk = Desk::with(Report::new().with(text("Text", &content)), cx);
    assert!(desk.find());
    desk.write("needle");
    assert!(desk.has_text("1 of 2"));

    desk.show(Report::new().with(marks(content)));
    assert!(desk.find());
    desk.write("needle");
    assert!(desk.has_text("1 of 2"));
    desk.press("escape");
    assert!(!desk.has_text("1 of 2"));
    desk.press("cmd-c");
    assert_eq!(desk.clipboard().0, "Needle");
}

#[gpui_kit::test]
fn a_result_without_a_table_and_a_text_has_nothing_to_find(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    assert!(!desk.find());
    desk.show(Report::new().note(Tone::Good, "Valid."));
    assert!(!desk.find());
    desk.show(Report::new().with(text("Key", "one").secret()));
    assert!(!desk.find(), "the text is hidden");
    desk.click(("section", 0), "reveal");
    assert!(desk.find());
}

#[gpui_kit::test]
fn the_view_scrolls_to_the_filter(cx: &mut TestAppContext) {
    let facts = (0..60).map(|row| Fact::new(format!("Name {row}"), "value"));
    let report = Report::new()
        .facts("Facts", facts.collect())
        .with(table("Rows", 30))
        .with(table("Second", 30))
        .with(table("Third", 30))
        .with(table("Fourth", 30));
    let mut desk = Desk::with(report, cx);
    let top = |desk: &mut Desk<'_>| {
        let filter = desk.act(|window, _| window.try_find_by_label("Filter Rows"));
        filter.map(|filter| filter.bounds().top())
    };
    let view = desk.act(|window, _| window.find("report").bounds());
    assert!(top(&mut desk).is_none_or(|top| top > view.bottom()));
    assert!(desk.find());
    let first = top(&mut desk).unwrap();
    assert!(
        first > view.top() && first < view.top() + px(120.),
        "{first:?}"
    );
    // A visible part does not move.
    assert!(desk.find());
    assert_eq!(top(&mut desk), Some(first));
}
