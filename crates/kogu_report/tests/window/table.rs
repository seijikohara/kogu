//! Tables that the user sorts, filters, and copies.

use std::time::{Duration, Instant};

use gpui_kit::{
    ScrollDelta, TestAppContext, point, px,
    test::{TestQueryExt as _, TestWindowExt as _},
};
use kogu_report::ReportEvent;
use kogu_tool::{Cell, Clipping, Column, Part, Report, Tone};

use crate::Desk;

const TABLE: (&str, usize) = ("section", 0);
/// More rows than a window can show.
const HUGE: usize = 100_000;
const STEPS: u32 = 20;
/// The window draws several times for a step of a test.
const DRAWINGS: u32 = 3;
/// A build for tests is much slower than the app.
const SLOW: Duration = Duration::from_millis(250);

fn files() -> Report {
    let row = |name: &str, size, bytes| vec![name.into(), Cell::ordered(size, bytes)];
    Report::new().with(Part::Table(kogu_tool::Table {
        title: "Files".to_owned(),
        columns: vec![Column::code("Name"), Column::number("Size")],
        rows: vec![
            row("b.txt", "10 KB", 10_000.),
            row("c, d.txt", "9 bytes", 9.),
            row("a.txt", "1 MB", 1_000_000.),
        ],
    }))
}

fn numbers(count: usize) -> Report {
    let row = |number: usize| vec![Cell::from(format!("row {number}")), "value".into()];
    Report::new().with(Part::Table(kogu_tool::Table {
        title: "Numbers".to_owned(),
        columns: vec![Column::new("Name"), Column::new("Value")],
        rows: (0..count).map(row).collect(),
    }))
}

/// Returns the first texts of the rows from the top to the bottom.
fn names(desk: &mut Desk, ending: &str) -> Vec<String> {
    let texts = desk.act(|window, _| gpui_kit::base::test_support::texts(window));
    let texts = texts.iter().map(|text| text.text().to_owned());
    texts.filter(|text| text.contains(ending)).collect()
}

#[gpui_kit::test]
fn a_header_changes_the_order(cx: &mut TestAppContext) {
    let mut desk = Desk::with(files(), cx);
    assert_eq!(names(&mut desk, ".txt"), ["b.txt", "c, d.txt", "a.txt"]);
    assert!(desk.has_label("Sort by Size"));
    desk.click(TABLE, ("sort", 1_usize));
    assert_eq!(names(&mut desk, ".txt"), ["c, d.txt", "b.txt", "a.txt"]);
    assert!(desk.has_label("Sort by Size, ascending"));
    // The keyboard has the same effect.
    for _ in 0..10 {
        let label = Some("Sort by Size, ascending");
        let mut elements = desk.elements().into_iter();
        if elements.any(|element| element.focused() == Some(true) && element.label() == label) {
            break;
        }
        desk.press("tab");
    }
    desk.press("enter");
    assert_eq!(names(&mut desk, ".txt"), ["a.txt", "b.txt", "c, d.txt"]);
    assert!(desk.has_label("Sort by Size, descending"));
    // A new result with the same columns has the same order.
    desk.show(files());
    assert_eq!(names(&mut desk, ".txt"), ["a.txt", "b.txt", "c, d.txt"]);
    desk.click(TABLE, ("sort", 1_usize));
    assert_eq!(names(&mut desk, ".txt"), ["b.txt", "c, d.txt", "a.txt"]);
}

#[gpui_kit::test]
fn a_column_has_space_for_its_widest_value(cx: &mut TestAppContext) {
    // The Japanese name has more bytes than the other name, but needs less space.
    let names = ["佐倉 ひなた", "Theo Lindqvist"];
    let rows = names.map(|name| vec![name.into(), "value".into()]);
    let table = kogu_tool::Table {
        title: "People".to_owned(),
        columns: vec![Column::new("Name"), Column::new("Value")],
        rows: rows.into(),
    };
    let mut desk = Desk::with(Report::new().with(Part::Table(table)), cx);
    // Each character has the same width in a test, unless the column cuts the value.
    let texts = desk.act(|window, _| gpui_kit::base::test_support::texts(window));
    let widths = names.map(|name| {
        let text = texts.iter().find(|text| text.text() == name).unwrap();
        text.bounds().size.width / name.chars().count() as f32
    });
    assert!((widths[0] - widths[1]).abs() < px(0.1), "{widths:?}");
}

#[gpui_kit::test]
fn a_long_table_has_a_filter(cx: &mut TestAppContext) {
    let mut desk = Desk::with(files(), cx);
    assert!(!desk.has_label("Filter Files"));
    desk.show(numbers(1_234));
    assert!(desk.has_text("1,234 rows"));
    let filter = desk.act(|window, _| window.find_by_label("Filter Numbers").bounds());
    desk.click_at(filter.center());
    desk.write("ROW 123");
    assert!(desk.has_text("5 of 1,234 rows"));
    assert_eq!(names(&mut desk, "row 123").len(), 5);
    // A new result with the same columns has the same filter, also for few rows.
    desk.show(numbers(3));
    assert!(desk.has_text("0 of 3 rows"));
    assert!(desk.has_text("No row contains the filter"));
    desk.show(numbers(200));
    assert!(desk.has_text("1 of 200 rows"));
}

#[gpui_kit::test]
fn a_table_has_copies_a_file_and_a_use(cx: &mut TestAppContext) {
    let mut desk = Desk::with(files(), cx);
    desk.click(TABLE, ("sort", 0_usize));
    desk.click(TABLE, "copy");
    let text = "Name\tSize\na.txt\t1 MB\nb.txt\t10 KB\nc, d.txt\t9 bytes\n";
    assert_eq!(desk.clipboard(), (text.to_owned(), false));
    assert!(desk.has_text("Copied Files"));

    desk.click(TABLE, "formats");
    desk.press("down");
    desk.press("enter");
    let csv = "Name,Size\na.txt,1 MB\nb.txt,10 KB\n\"c, d.txt\",9 bytes\n";
    assert_eq!(desk.clipboard().0, csv);
    desk.click(TABLE, "formats");
    desk.press("down");
    desk.press("down");
    desk.press("enter");
    assert!(
        desk.clipboard()
            .0
            .starts_with("| Name | Size |\n| --- | ---: |\n")
    );

    desk.click(TABLE, "use");
    let clipping = Clipping::Text {
        text: csv.into(),
        is_secret: false,
    };
    assert_eq!(desk.events(), [ReportEvent::Use(clipping)]);

    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("files.csv");
    desk.click(TABLE, "save");
    desk.cx.simulate_new_path_selection(|_| Some(path.clone()));
    desk.act(|_, _| {});
    assert_eq!(std::fs::read_to_string(&path).unwrap(), csv);
}

#[gpui_kit::test]
fn the_user_copies_the_selected_rows(cx: &mut TestAppContext) {
    let mut desk = Desk::with(files(), cx);
    let row = desk.act(|window, _| window.find(("row", 1_usize)).bounds());
    desk.click_at(row.center());
    desk.press("cmd-c");
    assert_eq!(
        desk.clipboard().0,
        "\"c, d.txt\"\t9 bytes\n".replace('"', "")
    );
    assert!(desk.has_text("Copied 1 row"));
    desk.press("shift-down");
    desk.press("cmd-c");
    assert_eq!(desk.clipboard().0, "c, d.txt\t9 bytes\na.txt\t1 MB\n");
    // The selected rows stay selected in another order.
    desk.click(TABLE, ("sort", 0_usize));
    desk.press("tab");
    desk.press("tab");
    desk.press("cmd-c");
    assert_eq!(desk.clipboard().0, "a.txt\t1 MB\nc, d.txt\t9 bytes\n");
    // A new content can have other values in the same rows.
    desk.show(files());
    desk.press("cmd-c");
    desk.press("cmd-a");
    desk.press("cmd-c");
    assert!(desk.has_text("Copied 3 rows"));
}

#[gpui_kit::test]
fn a_meaning_has_an_icon_and_an_empty_table_has_a_message(cx: &mut TestAppContext) {
    let table = |rows| kogu_tool::Table {
        title: "Checks".to_owned(),
        columns: vec![Column::new("Name")],
        rows,
    };
    let mut desk = Desk::with(Report::new().with(Part::Table(table(Vec::new()))), cx);
    assert!(desk.has_text("The table has no rows"));
    let cell = Cell::from("Expired").tone(Tone::Bad);
    desk.show(Report::new().with(Part::Table(table(vec![vec![cell], vec![]]))));
    assert!(desk.has_text("Expired"));
    assert!(desk.has_text("2 rows"));
}

#[gpui_kit::test]
fn a_huge_table_does_not_block_the_window(cx: &mut TestAppContext) {
    let mut desk = Desk::with(numbers(HUGE), cx);
    let start = Instant::now();
    for _ in 0..STEPS {
        let delta = ScrollDelta::Pixels(point(px(0.), px(-3_000.)));
        desk.act(|window, cx| window.scroll("table", delta, cx));
    }
    let time = start.elapsed() / STEPS / DRAWINGS;
    println!("A drawing needed {time:?}");
    assert!(time < SLOW, "{time:?}");
    // The position stays for a new result.
    let first = names(&mut desk, "row ")[0].clone();
    assert_ne!(first, "row 0");
    desk.show(numbers(HUGE));
    assert_eq!(names(&mut desk, "row ")[0], first);
    // A new order starts at the top.
    desk.click(TABLE, ("sort", 0_usize));
    desk.click(TABLE, ("sort", 0_usize));
    assert_eq!(names(&mut desk, "row ")[0], format!("row {}", HUGE - 1));
}
