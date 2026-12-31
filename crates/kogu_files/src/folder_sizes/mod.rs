//! The tool that shows what uses the space in a folder.

mod measure;
#[cfg(test)]
mod tests;

use std::path::Path;

use kogu_tool::{
    Cell, Column, Control, Fact, Field, Group, Info, Input, Problem, Report, Table, Tool, Tree,
    TreeNode, Trigger, Wants, format,
};

use crate::disk;
use measure::{Item, Kind, Measured, measure};

static INFO: Info = Info {
    id: "folder-sizes",
    name: "Folder Sizes",
    summary: "Find what uses the space in a folder",
    group: Group::Files,
    keywords: &["disk usage", "du", "space", "tree", "large files"],
    icon: "chart-pie",
    contacts: None,
};

/// The number of items of a folder that always have a row.
const ALWAYS_SHOWN: usize = 5;
/// The highest number of rows for one folder.
const SHOWN: usize = 30;
/// An item below the part of its folder is small.
const SMALL_SHARE: f64 = 0.01;
/// An item below the part of the complete space is small. The value limits the size of
/// the tree.
const SMALL_TOTAL_SHARE: f64 = 0.0001;
/// The highest number of rows in the table of the types.
const KINDS_SHOWN: usize = 100;

/// Shows what uses the space in a folder.
#[derive(Debug)]
pub struct FolderSizes;

impl Tool for FolderSizes {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn fields(&self, _: &Input) -> Vec<Field> {
        vec![
            Field::paths("source", "Folder", Wants::Folder),
            Field::number("depth", "Levels", 4, 1, 10),
            Field::switch("shows_hidden", "Show hidden items", false),
        ]
    }

    fn trigger(&self, _: &Input) -> Trigger {
        Trigger::Request { label: "Measure" }
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        let path = input.paths("source").first();
        let root = disk::folder(path.ok_or_else(|| Problem::new("There is no folder."))?)?;
        let depth = usize::try_from(input.number("depth")).unwrap_or(1).max(1);
        let measured = measure(&root, depth, control)?;
        Ok(report(&root, &measured, input.is_on("shows_hidden")))
    }
}

fn report(root: &Path, measured: &Measured, shows_hidden: bool) -> Report {
    let sum = measured
        .folders
        .first()
        .map_or_else(Kind::default, |folder| folder.sum);
    let count = |number: usize| format::number(number as u64);
    let mut facts = vec![
        Fact::new("Space on the disk", format::bytes(sum.used)),
        Fact::new("Size of the content", format::bytes(sum.size)),
        Fact::new("Files", count(sum.files)),
        Fact::new("Folders", count(measured.folder_count)),
    ];
    if measured.links > 0 {
        facts.push(
            Fact::new("Other names of the same files", count(measured.links))
                .note("hard links without an own size"),
        );
    }
    let mut report = Report::new().facts("Total", facts);
    measured
        .skipped
        .report(&mut report, "Their content uses no space on the disk.");
    let context = Context {
        measured,
        shows_hidden,
        total: sum.used,
    };
    let tree = Tree {
        title: "Largest items".to_owned(),
        roots: vec![TreeNode {
            label: format::file_name(root),
            detail: detail(sum),
            share: None,
            path: Some(root.to_path_buf()),
            children: context.rows(0),
            ..TreeNode::default()
        }],
    };
    report.push(tree);
    if !measured.kinds.is_empty() {
        report.push(kinds(measured, sum));
    }
    report
}

/// Describes the size of an item. The size of the content follows only if it differs
/// from the space on the disk by more than a fifth.
fn detail(sum: Kind) -> String {
    let used = format::bytes(sum.used);
    if sum.size.abs_diff(sum.used) > sum.used / 5 && sum.size.abs_diff(sum.used) > 1_000_000 {
        format!("{used} on the disk, {} of content", format::bytes(sum.size))
    } else {
        used
    }
}

struct Context<'a> {
    measured: &'a Measured,
    shows_hidden: bool,
    total: u64,
}

impl Context<'_> {
    /// Returns the rows of a folder. The number of levels is small, so the recursion is
    /// safe.
    fn rows(&self, folder: usize) -> Vec<TreeNode> {
        let folder = &self.measured.folders[folder];
        let sum = folder.sum.used;
        let (hidden, mut visible): (Vec<_>, Vec<_>) = folder
            .items
            .iter()
            .partition(|item| item.is_hidden && !self.shows_hidden);
        visible.sort_by(|a, b| {
            b.sum
                .used
                .cmp(&a.sum.used)
                .then_with(|| a.name.cmp(&b.name))
        });
        let mut other = folder.other;
        let mut hidden_sum = folder.other_hidden;
        let mut hidden_count = hidden_sum.files;
        if self.shows_hidden {
            other = add(other, hidden_sum);
            (hidden_sum, hidden_count) = (Kind::default(), 0);
        }
        let mut other_count = other.files;
        let mut rows = Vec::new();
        for (index, item) in visible.iter().enumerate() {
            let is_last = index + 1 == visible.len() && other_count == 0;
            if is_last || self.is_shown(index, item, sum) {
                rows.push((item.sum.used, self.row(item, sum)));
            } else {
                other = add(other, item.sum);
                other_count += 1;
            }
        }
        for item in hidden {
            hidden_sum = add(hidden_sum, item.sum);
            hidden_count += 1;
        }
        if hidden_count > 0 {
            let label = format::count(hidden_count, "hidden item");
            let row = summary(label, hidden_sum, sum);
            let position = rows.partition_point(|(used, _)| *used >= hidden_sum.used);
            rows.insert(position, (hidden_sum.used, row));
        }
        let mut rows: Vec<_> = rows.into_iter().map(|(_, row)| row).collect();
        if other_count > 0 {
            let label = format::count(other_count, "other item");
            rows.push(summary(label, other, sum));
        }
        rows
    }

    fn is_shown(&self, index: usize, item: &Item, sum: u64) -> bool {
        let part = |total: u64| item.sum.used as f64 / total.max(1) as f64;
        index < ALWAYS_SHOWN
            || (index < SHOWN && part(sum) >= SMALL_SHARE && part(self.total) >= SMALL_TOTAL_SHARE)
    }

    fn row(&self, item: &Item, sum: u64) -> TreeNode {
        TreeNode {
            label: item.name.clone(),
            detail: detail(item.sum),
            share: Some(share(item.sum.used, sum)),
            path: Some(item.path.clone()),
            children: item
                .folder
                .map_or_else(Vec::new, |folder| self.rows(folder)),
            ..TreeNode::default()
        }
    }
}

/// Creates a row for several items.
fn summary(label: String, items: Kind, sum: u64) -> TreeNode {
    TreeNode {
        label,
        detail: detail(items),
        share: Some(share(items.used, sum)),
        ..TreeNode::default()
    }
}

fn add(mut sum: Kind, other: Kind) -> Kind {
    sum.add(other);
    sum
}

fn share(part: u64, sum: u64) -> f32 {
    if sum == 0 {
        0.0
    } else {
        (part as f64 / sum as f64) as f32
    }
}

/// Returns the table of the types, from the largest to the smallest one.
fn kinds(measured: &Measured, sum: Kind) -> Table {
    let mut kinds: Vec<_> = measured
        .kinds
        .iter()
        .map(|(extension, kind)| {
            let label = if extension.is_empty() {
                "No extension".to_owned()
            } else {
                format!(".{extension}")
            };
            (label, *kind)
        })
        .collect();
    kinds.sort_by(|a, b| b.1.used.cmp(&a.1.used).then_with(|| a.0.cmp(&b.0)));
    if kinds.len() > KINDS_SHOWN {
        let other = kinds.split_off(KINDS_SHOWN);
        let label = format::count(other.len(), "other type");
        let sum = other
            .iter()
            .fold(Kind::default(), |sum, (_, kind)| add(sum, *kind));
        kinds.push((label, sum));
    }
    let rows = kinds.into_iter().map(|(label, kind)| {
        let share = f64::from(share(kind.used, sum.used));
        vec![
            Cell::from(label),
            Cell::ordered(format::number(kind.files as u64), kind.files as f64),
            Cell::ordered(format::bytes(kind.used), kind.used as f64),
            Cell::ordered(format::bytes(kind.size), kind.size as f64),
            Cell::ordered(format!("{:.1}%", share * 100.0), share),
        ]
    });
    Table {
        title: "Types".to_owned(),
        columns: vec![
            Column::new("Extension"),
            Column::number("Files"),
            Column::number("Space on the disk"),
            Column::number("Size of the content"),
            Column::number("Share"),
        ],
        rows: rows.collect(),
    }
}
