//! Invented results with the parts that have a structure.

use std::{path::PathBuf, sync::Arc};

use gpui_kit::{App, Window, test::TestWindowExt as _};
use kogu_tool::{Bytes, FileEntry, FileGroup, Files, Report, Tone, Tree, TreeNode};

fn node(label: &str, detail: &str, share: Option<f32>, children: Vec<TreeNode>) -> TreeNode {
    TreeNode {
        label: label.to_owned(),
        detail: detail.to_owned(),
        share,
        path: share.map(|_| PathBuf::from("/tmp/lanterns").join(label)),
        children,
        ..TreeNode::default()
    }
}

/// The sizes in a folder, as the tool for the space on a disk shows them.
pub fn tree() -> Report {
    let photos = vec![
        node("2025", "4.10 GB, 812 files", Some(0.66), Vec::new()),
        node("2024", "2.10 GB, 430 files", Some(0.34), Vec::new()),
    ];
    let mut locked = node("Locked", "Kogu cannot read the folder", None, Vec::new());
    locked.tone = Tone::Caution;
    let drafts = vec![node("sketch.png", "310 KB", Some(1.), Vec::new())];
    let folders = vec![
        node("Photos", "6.20 GB, 1,242 files", Some(0.62), photos),
        node("Films", "2.80 GB, 14 files", Some(0.28), Vec::new()),
        node(
            "A folder with a very long name for the invoices of all paper lanterns since 1998",
            "990 MB, 3,120 files",
            Some(0.1),
            drafts,
        ),
        locked,
    ];
    Report::new().with(Tree {
        title: "Sizes".to_owned(),
        roots: vec![node("lanterns", "10.0 GB, 4,376 files", Some(1.), folders)],
    })
}

pub fn select_node(window: &mut Window, cx: &mut App) {
    window.click(("node", 1_usize), cx);
}

pub fn bytes() -> Report {
    let mut content = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    content.extend(b"A paper lantern, 12 cm. ".repeat(12));
    content.extend((0..=255).cycle().take(700));
    Report::new().with(Bytes {
        title: "Content".to_owned(),
        content: Arc::from(content),
        start: 0,
    })
}

pub fn select_bytes(window: &mut Window, cx: &mut App) {
    window.click(("bytes-row", 2_usize), cx);
    for _ in 0..3 {
        window.press("shift-down", cx);
    }
}

/// Files with the same content.
pub fn files() -> Report {
    let entry = |path: &str, is_selected| FileEntry {
        path: PathBuf::from("/tmp/lanterns").join(path),
        detail: "Changed 2025-11-03".to_owned(),
        is_selected,
    };
    let group = |title: &str, detail: &str, files| FileGroup {
        title: title.to_owned(),
        detail: detail.to_owned(),
        files,
    };
    Report::new()
        .note(
            Tone::Plain,
            "3 files are copies. They use up to 9.40 MB on the disk.",
        )
        .with(Files {
            title: "Files with the same content".to_owned(),
            groups: vec![
                group(
                    "3 copies",
                    "4.10 MB each",
                    vec![
                        entry("photos/2025/lantern.jpg", false),
                        entry("photos/for the web/lantern-large.jpg", true),
                        entry(
                            "a folder with a very long name/for the invoices/and/for the photos/of \
                             all lanterns/lantern (1).jpg",
                            true,
                        ),
                    ],
                ),
                group(
                    "2 copies",
                    "1.20 MB each",
                    vec![entry("films/a.mov", true), entry("films/old/a.mov", true)],
                ),
            ],
        })
}

pub fn select_file(window: &mut Window, cx: &mut App) {
    window.click(("file", 1_usize), cx);
}
