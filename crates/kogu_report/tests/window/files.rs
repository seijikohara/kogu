//! Groups of files that the user selects for the Trash.

use std::path::{Path, PathBuf};

use gpui_kit::{TestAppContext, test::TestWindowExt as _};
use kogu_report::ReportEvent;
use kogu_tool::{FileEntry, FileGroup, Files, Report};

use crate::Desk;

const FILES: (&str, usize) = ("section", 0);
const HUGE: usize = 10_000;

fn group(title: &str, files: &[(PathBuf, bool)]) -> FileGroup {
    let entry = |(path, is_selected): &(PathBuf, bool)| FileEntry {
        path: path.clone(),
        detail: "Changed 2026-01-01".to_owned(),
        is_selected: *is_selected,
    };
    FileGroup {
        title: title.to_owned(),
        detail: "1.20 KB each".to_owned(),
        files: files.iter().map(entry).collect(),
    }
}

fn report(groups: Vec<FileGroup>) -> Report {
    Report::new().with(Files {
        title: "Copies".to_owned(),
        groups,
    })
}

/// Creates two groups in a folder. The tool suggests the second and the third file.
fn copies(folder: &Path) -> (Report, Vec<PathBuf>) {
    let paths: Vec<_> = ["a.txt", "b.txt", "c.txt", "d.txt", "e.txt"]
        .iter()
        .map(|name| folder.join(name))
        .collect();
    for path in &paths {
        std::fs::write(path, [0; 1_200]).unwrap();
    }
    let file = |index: usize, is_selected| (paths[index].clone(), is_selected);
    let groups = vec![
        group("3 copies", &[file(0, false), file(1, true), file(2, true)]),
        group("2 copies", &[file(3, false), file(4, false)]),
    ];
    (report(groups), paths)
}

#[gpui_kit::test]
fn the_user_moves_the_selected_files_to_the_trash(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (report, paths) = copies(folder.path());
    let mut desk = Desk::with(report, cx);
    assert!(desk.has_text("5 files in 2 groups"));
    assert!(desk.has_text("2 of 5 selected, 2.40 KB"));
    assert!(desk.has_text("3 copies") && desk.has_text("1.20 KB each"));
    assert!(desk.has_text("a.txt") && desk.has_text("Changed 2026-01-01"));
    assert!(desk.has_label("Show a.txt in Finder"));

    desk.act(|window, cx| window.within(("file", 4_usize)).click("select", cx));
    assert!(desk.has_text("3 of 5 selected, 3.60 KB"));
    desk.click(FILES, "trash");
    let selected = [&paths[1], &paths[2], &paths[4]].map(Clone::clone);
    assert_eq!(desk.events(), [ReportEvent::Trash(selected.to_vec())]);
    // The view removes nothing.
    assert!(paths.iter().all(|path| path.exists()));
}

#[gpui_kit::test]
fn a_warning_appears_for_a_completely_selected_group(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (report, _) = copies(folder.path());
    let mut desk = Desk::with(report, cx);
    assert!(!desk.has_text("All files"));
    desk.act(|window, cx| window.within(("file", 0_usize)).click("select", cx));
    assert!(desk.has_text("All files of 1 group are selected. The group keeps no file."));
    desk.click(FILES, "select-suggested");
    assert!(!desk.has_text("All files"));
    desk.click(FILES, "select-none");
    assert!(desk.has_text("0 of 5 selected"));
    desk.click(FILES, "trash");
    assert!(desk.events().is_empty());
}

#[gpui_kit::test]
fn the_keyboard_selects_files(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (report, paths) = copies(folder.path());
    let mut desk = Desk::with(report.clone(), cx);
    desk.act(|window, cx| window.within(("file", 2_usize)).click("name", cx));
    desk.press("space");
    assert!(desk.has_text("1 of 5 selected"));
    // The keys skip the title of the next group.
    desk.press("down");
    desk.press("space");
    desk.press("cmd-c");
    assert_eq!(desk.clipboard().0, paths[3].to_str().unwrap());
    desk.click(FILES, "trash");
    let selected = vec![paths[1].clone(), paths[3].clone()];
    assert_eq!(desk.events(), [ReportEvent::Trash(selected)]);
    // The same files keep the selection of the user.
    desk.show(report);
    assert!(desk.has_text("2 of 5 selected"));
    desk.click(FILES, "copy");
    assert_eq!(desk.clipboard().0.lines().count(), 5);
}

#[gpui_kit::test]
fn another_file_to_keep_changes_the_selection(cx: &mut TestAppContext) {
    let [old, new] = ["/none/old", "/none/new"].map(PathBuf::from);
    let copies = |is_old_selected: bool| {
        let files = [
            (old.clone(), is_old_selected),
            (new.clone(), !is_old_selected),
        ];
        report(vec![group("2 copies", &files)])
    };
    let mut desk = Desk::with(copies(false), cx);
    desk.show(copies(true));
    desk.click(FILES, "trash");
    assert_eq!(desk.events(), [ReportEvent::Trash(vec![old])]);
}

#[gpui_kit::test]
fn a_missing_file_has_no_size(cx: &mut TestAppContext) {
    let files = [(PathBuf::from("/none/a"), true)];
    let mut desk = Desk::with(report(vec![group("1 copy", &files)]), cx);
    assert!(desk.has_text("1 of 1 selected"));
    assert!(!desk.has_text("0 bytes"));
    desk.show(report(Vec::new()));
    assert!(desk.has_text("There are no files"));
}

#[gpui_kit::test]
fn many_files_do_not_block_the_window(cx: &mut TestAppContext) {
    let path = |file| PathBuf::from(format!("/none/a folder with a name/file {file}.txt"));
    let groups = (0..HUGE / 4).map(|number| {
        let files: Vec<_> = (0..4).map(|file| (path(number * 4 + file), true)).collect();
        group("4 copies", &files)
    });
    let report = report(groups.collect());
    let mut desk = Desk::new(cx);
    desk.scroll_quickly(report, "files");
    assert!(!desk.has_text("file 0.txt"));
}
