//! The folders of an archive.

use std::collections::BTreeMap;

use kogu_tool::{Tone, Tree, TreeNode, format};

use super::listing::{Entry, Kind, leads_out, points_out, shorten};

/// The highest number of levels. The window visits the levels one inside the other, so
/// an invented path with many levels must not reach it.
const LEVELS: usize = 64;

#[derive(Default)]
struct Node {
    label: String,
    /// The information after the size.
    detail: Vec<String>,
    size: u64,
    is_folder: bool,
    tone: Tone,
    children: BTreeMap<String, usize>,
}

/// Returns the entries in their folders. Each level is in the order of the names.
pub fn tree(entries: &[Entry]) -> Tree {
    let mut nodes = vec![Node::default()];
    for entry in entries {
        let mut place = 0;
        nodes[0].size = nodes[0].size.saturating_add(entry.size);
        for part in parts(&entry.path) {
            nodes[place].is_folder = true;
            let next = nodes.len();
            let child = *nodes[place].children.entry(part.clone()).or_insert(next);
            if child == next {
                nodes.push(Node {
                    label: shorten(&part),
                    ..Node::default()
                });
            }
            place = child;
            nodes[place].size = nodes[place].size.saturating_add(entry.size);
        }
        let node = &mut nodes[place];
        node.is_folder |= entry.kind == Kind::Folder;
        let is_out = match &entry.kind {
            Kind::Link(Some(target)) => {
                node.detail.push(format!("link to {}", shorten(target)));
                points_out(&entry.path, target)
            }
            Kind::Link(None) => {
                node.detail.push("link".to_owned());
                false
            }
            Kind::HardLink(target) => {
                node.detail
                    .push(format!("same file as {}", shorten(target)));
                leads_out(target)
            }
            Kind::Special => {
                node.detail.push("device or pipe".to_owned());
                false
            }
            Kind::Folder | Kind::File => false,
        };
        if entry.is_executable {
            node.detail.push("executable".to_owned());
        }
        if is_out || leads_out(&entry.path) {
            node.tone = Tone::Bad;
        }
    }
    Tree {
        title: "Content".to_owned(),
        roots: children(&nodes, 0),
    }
}

/// Returns the names of the levels. The last name contains all deeper levels.
fn parts(path: &str) -> Vec<String> {
    let mut parts = Vec::new();
    if path.starts_with('/') {
        parts.push("/".to_owned());
    }
    let mut rest = path.trim_start_matches('/');
    while !rest.is_empty() {
        if parts.len() + 1 == LEVELS {
            parts.push(rest.to_owned());
            break;
        }
        let (part, next) = rest.split_once('/').unwrap_or((rest, ""));
        if !part.is_empty() && part != "." {
            parts.push(part.to_owned());
        }
        rest = next;
    }
    parts
}

/// Returns the entries of a folder. The number of levels is small, so the recursion is
/// safe.
fn children(nodes: &[Node], place: usize) -> Vec<TreeNode> {
    let folder = &nodes[place];
    let children = folder.children.values().map(|index| {
        let node = &nodes[*index];
        let mut detail = node.detail.clone();
        let is_link = detail.first().is_some_and(|text| text != "executable");
        if !is_link {
            detail.insert(0, format::bytes(node.size));
        }
        let share = (node.size as f64 / folder.size.max(1) as f64) as f32;
        TreeNode {
            label: node.label.clone(),
            detail: detail.join(", "),
            share: (!is_link).then_some(share),
            tone: node.tone,
            path: None,
            children: if node.is_folder {
                self::children(nodes, *index)
            } else {
                Vec::new()
            },
        }
    });
    children.collect()
}
