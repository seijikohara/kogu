use std::{fs, path::Path, process::Command};

use kogu_tool::{Control, Input, Part, Report, Table, Tool as _, Tree, TreeNode, testing};

use super::FolderSizes;

fn run(root: &Path, input: Input) -> Report {
    let input = input.with("source", vec![root.to_path_buf()]);
    testing::run(&FolderSizes, input).unwrap()
}

fn tree(report: &Report) -> &Tree {
    let tree = report.parts.iter().find_map(|part| match part {
        Part::Tree(tree) => Some(tree),
        _ => None,
    });
    tree.unwrap()
}

fn table(report: &Report) -> &Table {
    let table = report.parts.iter().find_map(|part| match part {
        Part::Table(table) => Some(table),
        _ => None,
    });
    table.unwrap()
}

fn labels(node: &TreeNode) -> Vec<&str> {
    node.children
        .iter()
        .map(|node| node.label.as_str())
        .collect()
}

#[test]
fn the_largest_items_are_first() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    fs::create_dir_all(root.join("large/deep")).unwrap();
    fs::create_dir(root.join("small")).unwrap();
    fs::write(root.join("large/deep/a.bin"), vec![1; 400_000]).unwrap();
    fs::write(root.join("large/b.txt"), vec![1; 100_000]).unwrap();
    fs::write(root.join("small/c.txt"), vec![1; 5000]).unwrap();
    let report = run(root, Input::new(""));
    let root_node = &tree(&report).roots[0];
    assert_eq!(labels(root_node), ["large", "small"]);
    let large = &root_node.children[0];
    assert_eq!(labels(large), ["deep", "b.txt"]);
    assert_eq!(
        large.path,
        Some(fs::canonicalize(root).unwrap().join("large"))
    );
    assert!(large.share.unwrap() > 0.9, "{large:?}");
    assert_eq!(report.fact("Size of the content"), Some("505.0 KB"));
    assert_eq!(report.fact("Files"), Some("3"));
    assert_eq!(report.fact("Folders"), Some("3"));
    // `du` is an independent program for the same number.
    let output = Command::new("/usr/bin/du").arg("-sk").arg(root).output();
    let output = String::from_utf8(output.unwrap().stdout).unwrap();
    let blocks: u64 = output.split_whitespace().next().unwrap().parse().unwrap();
    let used = kogu_tool::format::bytes(blocks * 1024);
    assert_eq!(report.fact("Space on the disk"), Some(used.as_str()));
    let table = table(&report);
    assert_eq!(table.rows[0][0].text, ".bin");
    assert_eq!(table.rows[1][0].text, ".txt");
    assert_eq!(table.rows[1][1].text, "2");
}

#[test]
fn a_folder_at_the_last_level_contains_the_deeper_sizes() {
    let folder = tempfile::tempdir().unwrap();
    fs::create_dir_all(folder.path().join("a/b/c")).unwrap();
    fs::write(folder.path().join("a/b/c/file"), vec![1; 50_000]).unwrap();
    let report = run(folder.path(), Input::new("").with("depth", 1));
    let root = &tree(&report).roots[0];
    assert_eq!(labels(root), ["a"]);
    assert!(root.children[0].children.is_empty());
    assert!(root.children[0].detail.contains("KB"), "{root:?}");
    let report = run(folder.path(), Input::new("").with("depth", 2));
    let root = &tree(&report).roots[0];
    assert_eq!(labels(&root.children[0]), ["b"]);
    assert!(root.children[0].children[0].children.is_empty());
}

#[test]
fn small_items_are_one_row() {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("large"), vec![1; 5_000_000]).unwrap();
    for index in 0..20 {
        fs::write(folder.path().join(format!("small {index}")), "x").unwrap();
    }
    let report = run(folder.path(), Input::new(""));
    let root = &tree(&report).roots[0];
    assert_eq!(root.children.len(), 6);
    assert_eq!(root.children[0].label, "large");
    assert_eq!(root.children[5].label, "16 other items");
    assert_eq!(root.children[5].path, None);
}

#[test]
fn a_folder_with_many_files_keeps_only_the_largest() {
    let folder = tempfile::tempdir().unwrap();
    for index in 0..500 {
        fs::write(folder.path().join(format!("{index}")), vec![1; 5000]).unwrap();
    }
    fs::write(folder.path().join("large"), vec![1; 900_000]).unwrap();
    let report = run(folder.path(), Input::new(""));
    let root = &tree(&report).roots[0];
    assert_eq!(root.children[0].label, "large");
    assert_eq!(root.children.last().unwrap().label, "496 other items");
    assert_eq!(report.fact("Files"), Some("501"));
    let shares: f32 = root.children.iter().filter_map(|node| node.share).sum();
    assert!((shares - 1.0).abs() < 0.01, "{shares}");
}

#[test]
fn hidden_items_count_but_have_one_row() {
    let folder = tempfile::tempdir().unwrap();
    fs::create_dir(folder.path().join(".cache")).unwrap();
    fs::write(folder.path().join(".cache/data"), vec![1; 90_000]).unwrap();
    fs::write(folder.path().join("file"), vec![1; 9000]).unwrap();
    let report = run(folder.path(), Input::new(""));
    let root = &tree(&report).roots[0];
    assert_eq!(labels(root), ["1 hidden item", "file"]);
    assert!(root.children[0].children.is_empty());
    assert_eq!(report.fact("Size of the content"), Some("99.0 KB"));
    let report = run(folder.path(), Input::new("").with("shows_hidden", true));
    let root = &tree(&report).roots[0];
    assert_eq!(labels(root), [".cache", "file"]);
}

#[test]
fn a_hard_link_counts_once() {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("a"), vec![1; 100_000]).unwrap();
    fs::hard_link(folder.path().join("a"), folder.path().join("b")).unwrap();
    let report = run(folder.path(), Input::new(""));
    assert_eq!(report.fact("Size of the content"), Some("100.0 KB"));
    assert_eq!(report.fact("Files"), Some("1"));
    assert_eq!(report.fact("Other names of the same files"), Some("1"));
}

#[test]
fn an_empty_folder_and_a_canceled_run_have_no_tree() {
    let folder = tempfile::tempdir().unwrap();
    let report = run(folder.path(), Input::new(""));
    assert!(tree(&report).roots[0].children.is_empty());
    let control = Control::default();
    control.cancel();
    let input = Input::new("").with("source", vec![folder.path().to_path_buf()]);
    let input = testing::complete(&FolderSizes, input);
    assert!(FolderSizes.run(&input, &control).unwrap_err().is_canceled());
}
