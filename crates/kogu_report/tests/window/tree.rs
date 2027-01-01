//! Trees that the user opens and closes.

use std::path::PathBuf;

use gpui_kit::{TestAppContext, px, test::TestWindowExt as _};
use kogu_report::ReportEvent;
use kogu_tool::{Clipping, Report, Tone, Tree, TreeNode};

use crate::Desk;

const TREE: (&str, usize) = ("section", 0);
/// More entries than a window can show.
const HUGE: usize = 100_000;

fn node(label: &str, detail: &str, children: Vec<TreeNode>) -> TreeNode {
    TreeNode {
        label: label.to_owned(),
        detail: detail.to_owned(),
        children,
        ..TreeNode::default()
    }
}

fn tree(roots: Vec<TreeNode>) -> Report {
    Report::new().with(Tree {
        title: "Items".to_owned(),
        roots,
    })
}

/// A folder with 60 files, which are too many for an open tree.
fn folder(size: &str) -> Report {
    let files = |count: usize| {
        let file = |number| node(&format!("file {number}"), "1 KB", Vec::new());
        (0..count).map(file).collect::<Vec<_>>()
    };
    let mut photos = node("Photos", size, files(50));
    photos.share = Some(0.5);
    photos.path = Some(PathBuf::from("/tmp/Home/Photos"));
    let mut broken = node("Broken", "", files(10));
    broken.tone = Tone::Bad;
    tree(vec![node("Home", "9 MB", vec![photos, broken])])
}

/// Returns the names of the visible entries.
fn labels(desk: &mut Desk) -> Vec<String> {
    let elements = desk.elements();
    let rows = elements
        .iter()
        .filter(|element| element.role() == Some(gpui_kit::Role::TreeItem));
    rows.filter_map(|row| Some(row.label()?.to_owned()))
        .collect()
}

fn selection(desk: &mut Desk) -> Option<String> {
    let elements = desk.elements();
    let row = elements.iter().find(|element| {
        element.role() == Some(gpui_kit::Role::TreeItem) && element.selected() == Some(true)
    });
    Some(row?.label()?.to_owned())
}

#[gpui_kit::test]
fn only_the_first_level_of_a_large_tree_is_open(cx: &mut TestAppContext) {
    let mut desk = Desk::with(folder("4 MB"), cx);
    assert_eq!(labels(&mut desk), ["Home, 9 MB", "Photos, 4 MB", "Broken"]);
    assert!(desk.has_text("63 entries"));
    // A small tree is open completely.
    let small = vec![node(
        "a",
        "",
        vec![node("b", "", vec![node("c", "", vec![])])],
    )];
    desk.view(|view, _, cx| view.clear(cx));
    desk.show(tree(small));
    assert_eq!(labels(&mut desk), ["a", "b", "c"]);
}

#[gpui_kit::test]
fn voiceover_reads_whether_an_entry_is_open(cx: &mut TestAppContext) {
    let mut desk = Desk::with(folder("4 MB"), cx);
    let state = |desk: &mut Desk, number: usize| {
        let row = desk.act(|window, _| window.find(("node", number)));
        row.description().map(ToOwned::to_owned)
    };
    assert_eq!(state(&mut desk, 0).as_deref(), Some("Expanded"));
    assert_eq!(state(&mut desk, 1).as_deref(), Some("Collapsed"));
    desk.click(TREE, ("node", 1_usize));
    desk.press("right");
    assert_eq!(state(&mut desk, 1).as_deref(), Some("Expanded"));
    assert_eq!(state(&mut desk, 2), None, "a file contains no entries");
}

#[gpui_kit::test]
fn the_keyboard_moves_and_opens(cx: &mut TestAppContext) {
    let mut desk = Desk::with(folder("4 MB"), cx);
    desk.click(TREE, ("node", 0_usize));
    desk.press("down");
    assert_eq!(selection(&mut desk).unwrap(), "Photos, 4 MB");
    desk.press("right");
    assert_eq!(labels(&mut desk)[2], "file 0, 1 KB");
    desk.press("right");
    assert_eq!(selection(&mut desk).unwrap(), "file 0, 1 KB");
    desk.press("cmd-c");
    assert_eq!(desk.clipboard().0, "file 0");
    desk.press("left");
    assert_eq!(selection(&mut desk).unwrap(), "Photos, 4 MB");
    desk.press("left");
    assert_eq!(labels(&mut desk).len(), 3);
    desk.press("end");
    assert_eq!(selection(&mut desk).unwrap(), "Broken");
    desk.press("enter");
    assert_eq!(labels(&mut desk).len(), 13);
    // The end is outside the window before the key.
    desk.press("home");
    desk.press("left");
    assert_eq!(labels(&mut desk), ["Home, 9 MB"]);
}

#[gpui_kit::test]
fn a_click_on_the_triangle_opens_an_entry(cx: &mut TestAppContext) {
    let mut desk = Desk::with(folder("4 MB"), cx);
    desk.act(|window, cx| window.within(("node", 2_usize + 50)).click("triangle", cx));
    assert_eq!(labels(&mut desk).len(), 13);
    // The state stays for a result with the same names.
    desk.show(folder("5 MB"));
    assert_eq!(labels(&mut desk).len(), 13);
    assert!(desk.has_text("Photos, 5 MB"));
    desk.click(TREE, "open-all");
    assert!(labels(&mut desk).len() > 13);
    desk.click(TREE, "open-all");
    assert_eq!(labels(&mut desk), ["Home, 9 MB"]);
}

#[gpui_kit::test]
fn a_file_has_commands_and_a_tree_has_a_text(cx: &mut TestAppContext) {
    let mut desk = Desk::with(folder("4 MB"), cx);
    assert!(desk.has_label("Show Photos in Finder"));
    assert!(!desk.has_label("Show Broken in Finder"));
    desk.act(|window, cx| window.within(("node", 1_usize)).click("copy-path", cx));
    assert_eq!(desk.clipboard().0, "/tmp/Home/Photos");
    // The bar has the part of the width.
    let (row, share) = desk.act(|window, _| {
        let row = window.find(("node", 1_usize)).bounds().size.width;
        let share = window.within(("node", 1_usize)).find("share");
        (row, share.bounds().size.width)
    });
    assert!((share - row / 2.).abs() < px(1.), "{share} of {row}");

    desk.click(TREE, "copy");
    let text = desk.clipboard().0;
    assert!(text.starts_with("Home: 9 MB\n  Photos: 4 MB\n    file 0: 1 KB\n"));
    assert!(desk.has_text("Copied Items"));
    desk.click(TREE, "use");
    assert_eq!(desk.events(), [ReportEvent::Use(Clipping::text(text))]);
}

#[gpui_kit::test]
fn an_empty_tree_has_a_message(cx: &mut TestAppContext) {
    let mut desk = Desk::with(tree(Vec::new()), cx);
    assert!(desk.has_text("The tree is empty"));
}

#[gpui_kit::test]
fn a_huge_tree_does_not_block_the_window(cx: &mut TestAppContext) {
    let roots = (0..HUGE / 100).map(|folder| {
        let files = (0..99).map(|file| node(&format!("file {file}"), "1 KB", Vec::new()));
        node(&format!("folder {folder}"), "99 KB", files.collect())
    });
    let report = tree(roots.collect());
    let mut desk = Desk::with(report.clone(), cx);
    desk.click(TREE, "open-all");
    // A new result keeps the open entries.
    desk.scroll_quickly(report, "tree");
    assert_ne!(labels(&mut desk)[0], "folder 0, 99 KB");
}
