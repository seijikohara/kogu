//! The entries of a tree in the order of the rows.

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash as _, Hasher as _},
    slice,
};

use kogu_tool::TreeNode;

/// A tree with at most this number of entries is open completely at first.
const OPEN_ENTRIES: usize = 40;

/// An entry without its content. The numbers of the entries below follow its own number.
struct Entry {
    parent: Option<usize>,
    /// The position in the list of the parent.
    position: usize,
    depth: usize,
    /// The number after the last entry below.
    end: usize,
    /// The identity in the next result. It depends on the names from the top.
    key: u64,
    is_open: bool,
}

#[derive(Default)]
pub struct Nodes {
    entries: Vec<Entry>,
}

/// Returns the identity of an entry. Entries with the same name below one parent differ in
/// `occurrence`.
fn key(parent: Option<u64>, label: &str, occurrence: usize) -> u64 {
    let mut hasher = DefaultHasher::new();
    (parent, label, occurrence).hash(&mut hasher);
    hasher.finish()
}

/// The entries below one parent during the numbering.
struct Level<'a> {
    parent: Option<usize>,
    nodes: slice::Iter<'a, TreeNode>,
    position: usize,
    occurrences: HashMap<&'a str, usize>,
}

impl<'a> Level<'a> {
    fn new(parent: Option<usize>, nodes: &'a [TreeNode]) -> Self {
        Self {
            parent,
            nodes: nodes.iter(),
            position: 0,
            occurrences: HashMap::new(),
        }
    }
}

impl Nodes {
    /// Numbers the entries. The entries of a previous result with the same names stay open
    /// or closed.
    pub fn new(roots: &[TreeNode], previous: &Self) -> Self {
        let mut entries: Vec<Entry> = Vec::new();
        // A tool can return deep trees, so a recursion could use the complete stack.
        let mut levels = vec![Level::new(None, roots)];
        while let Some(level) = levels.last_mut() {
            let Some(node) = level.nodes.next() else {
                if let Some(parent) = level.parent {
                    entries[parent].end = entries.len();
                }
                levels.pop();
                continue;
            };
            let occurrence = level.occurrences.entry(&node.label).or_default();
            let parent = level.parent;
            let above = parent.map(|parent| entries[parent].key);
            let number = entries.len();
            entries.push(Entry {
                parent,
                position: level.position,
                depth: parent.map_or(0, |parent| entries[parent].depth + 1),
                end: number + 1,
                key: key(above, &node.label, *occurrence),
                is_open: false,
            });
            *occurrence += 1;
            level.position += 1;
            if !node.children.is_empty() {
                levels.push(Level::new(Some(number), &node.children));
            }
        }
        let states: HashMap<u64, bool> = previous
            .entries
            .iter()
            .enumerate()
            .filter(|(number, _)| previous.has_children(*number))
            .map(|(_, entry)| (entry.key, entry.is_open))
            .collect();
        let is_small = entries.len() <= OPEN_ENTRIES;
        for entry in &mut entries {
            let is_open = states.get(&entry.key).copied();
            entry.is_open = is_open.unwrap_or(is_small || entry.depth == 0);
        }
        Self { entries }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn has_children(&self, number: usize) -> bool {
        self.entries[number].end > number + 1
    }

    pub fn is_open(&self, number: usize) -> bool {
        self.has_children(number) && self.entries[number].is_open
    }

    pub fn depth(&self, number: usize) -> usize {
        self.entries[number].depth
    }

    pub fn parent(&self, number: usize) -> Option<usize> {
        self.entries[number].parent
    }

    /// Returns the entry with the names of an entry of another result.
    pub fn find(&self, other: &Self, number: usize) -> Option<usize> {
        let key = other.entries.get(number)?.key;
        self.entries.iter().position(|entry| entry.key == key)
    }

    pub fn set_open(&mut self, number: usize, is_open: bool) {
        self.entries[number].is_open = is_open;
    }

    pub fn set_all_open(&mut self, is_open: bool) {
        for entry in &mut self.entries {
            entry.is_open = is_open;
        }
    }

    pub fn is_all_open(&self) -> bool {
        (0..self.len()).all(|number| self.entries[number].is_open || !self.has_children(number))
    }

    /// Returns the numbers of the entries whose parents are open.
    pub fn visible(&self) -> Vec<usize> {
        let mut rows = Vec::new();
        let mut number = 0;
        while number < self.len() {
            rows.push(number);
            number = if self.entries[number].is_open {
                number + 1
            } else {
                self.entries[number].end
            };
        }
        rows
    }

    /// Returns the content of an entry.
    pub fn node<'a>(&self, roots: &'a [TreeNode], number: usize) -> Option<&'a TreeNode> {
        let mut positions = Vec::new();
        let mut current = Some(number);
        while let Some(number) = current {
            let entry = self.entries.get(number)?;
            positions.push(entry.position);
            current = entry.parent;
        }
        let mut nodes = roots;
        let mut found = None;
        for position in positions.into_iter().rev() {
            let node = nodes.get(position)?;
            nodes = &node.children;
            found = Some(node);
        }
        found
    }
}

/// Returns the tree as a text. Two spaces indent each level.
pub fn write(roots: &[TreeNode]) -> String {
    let mut text = String::new();
    let mut levels = vec![roots.iter()];
    while let Some(level) = levels.last_mut() {
        let Some(node) = level.next() else {
            levels.pop();
            continue;
        };
        text.push_str(&"  ".repeat(levels.len() - 1));
        text.push_str(&node.label);
        if !node.detail.is_empty() {
            text.push_str(": ");
            text.push_str(&node.detail);
        }
        text.push('\n');
        levels.push(node.children.iter());
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(label: &str, children: Vec<TreeNode>) -> TreeNode {
        TreeNode {
            label: label.to_owned(),
            children,
            ..TreeNode::default()
        }
    }

    fn leaves(count: usize) -> Vec<TreeNode> {
        (0..count).map(|_| node("leaf", Vec::new())).collect()
    }

    #[test]
    fn only_a_small_tree_is_open_completely() {
        let roots = [node("a", vec![node("b", leaves(1))]), node("c", leaves(2))];
        let nodes = Nodes::new(&roots, &Nodes::default());
        assert_eq!(nodes.visible(), [0, 1, 2, 3, 4, 5]);
        assert!(nodes.is_all_open());
        assert_eq!(nodes.depth(2), 2);
        assert_eq!(nodes.parent(4), Some(3));
        assert_eq!(nodes.node(&roots, 1).unwrap().label, "b");
        assert_eq!(nodes.node(&roots, 5).unwrap().label, "leaf");

        let roots = [node("a", vec![node("b", leaves(50)), node("c", leaves(1))])];
        let nodes = Nodes::new(&roots, &Nodes::default());
        assert_eq!(nodes.visible(), [0, 1, 52]);
        assert!(!nodes.is_all_open());
    }

    #[test]
    fn an_entry_with_the_same_names_keeps_its_state() {
        let old = [
            node("a", leaves(1)),
            node("a", leaves(1)),
            node("b", leaves(1)),
        ];
        let mut previous = Nodes::new(&old, &Nodes::default());
        previous.set_open(2, false);
        // The entry has another position.
        let new = [
            node("new", leaves(1)),
            node("a", leaves(3)),
            node("a", leaves(3)),
        ];
        let nodes = Nodes::new(&new, &previous);
        assert_eq!(nodes.visible(), [0, 1, 2, 3, 4, 5, 6]);
        assert!(nodes.is_open(2) && !nodes.is_open(6));
        assert_eq!(nodes.find(&previous, 2), Some(6));
        assert_eq!(nodes.find(&previous, 4), None);
    }

    #[test]
    fn a_deep_tree_needs_no_recursion() {
        // The removal of a deep tree is recursive, so the depth has a limit.
        let mut tree = node("leaf", Vec::new());
        for _ in 0..1_000 {
            tree = node("level", vec![tree]);
        }
        let roots = [tree];
        let nodes = Nodes::new(&roots, &Nodes::default());
        assert_eq!(nodes.len(), 1_001);
        assert_eq!(nodes.node(&roots, 1_000).unwrap().label, "leaf");
        assert_eq!(write(&roots).lines().count(), 1_001);
    }

    #[test]
    fn a_text_has_the_levels_of_the_tree() {
        let mut roots = [node("a", leaves(1)), node("b", Vec::new())];
        roots[1].detail = "2 KB".to_owned();
        assert_eq!(write(&roots), "a\n  leaf\nb: 2 KB\n");
    }
}
