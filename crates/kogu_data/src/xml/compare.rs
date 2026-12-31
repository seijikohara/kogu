//! Finds the differences between two XML texts.

use std::{borrow::Cow, collections::HashMap};

use kogu_tool::{Control, Problem};

use super::{
    format::{Inside, inside},
    tree::{Attribute, Element, Tree, XmlKind, decode_attribute, normalize_lines},
};
use crate::{
    compare::{Change, Differences},
    json,
    value::Kind,
};

/// The highest number of siblings between a node and its partner on the other side. A higher
/// number would need too much time for two long lists without a common name.
const MAX_DISTANCE: usize = 100;

/// Compares two trees in the order of their nodes. The order of the attributes, the comments,
/// the instructions, the document type, and the indentation between elements have no effect.
///
/// # Errors
///
/// Returns a problem if the user canceled the tool.
pub fn compare(left: &Tree, right: &Tree, control: &Control) -> Result<Differences, Problem> {
    let mut comparison = Comparison {
        left: Side::new(left),
        right: Side::new(right),
        control,
        path: Vec::new(),
        result: Differences::default(),
    };
    let (root, other) = (comparison.left.root(), comparison.right.root());
    comparison.path.push(comparison.left.name(&root).to_owned());
    comparison.pair(&root, &other)?;
    Ok(comparison.result)
}

/// Returns whether two trees have the same document type: the place of the external part, and
/// the text of the internal part. A document type with only a name has no effect.
pub fn has_same_doctype(left: &Tree, right: &Tree) -> bool {
    let content = |tree: &Tree| {
        let mut nodes = tree.nodes.iter();
        let node = nodes.find(|node| matches!(node.kind, XmlKind::Doctype))?;
        let text = &tree.source[node.span.clone()];
        let text = text.trim_start_matches("<!DOCTYPE").trim_start();
        let text = text.strip_suffix('>').unwrap_or(text);
        let start = text.find(|c: char| c.is_ascii_whitespace() || c == '[')?;
        let content = text[start..].trim();
        (!content.is_empty()).then(|| normalize_lines(content).into_owned())
    };
    content(left) == content(right)
}

/// Returns whether two trees have the same processing instructions in the same order. The XML
/// declaration is not an instruction.
pub fn has_same_instructions(left: &Tree, right: &Tree) -> bool {
    instructions(left).eq(instructions(right))
}

fn instructions<'a>(tree: &'a Tree) -> impl Iterator<Item = (&'a str, Cow<'a, str>)> {
    tree.nodes.iter().filter_map(|node| match node.kind {
        XmlKind::Instruction(target, content) if target != "xml" => {
            Some((target, normalize_lines(content)))
        }
        _ => None,
    })
}

/// A part of an element that the comparison looks at.
#[derive(Debug, PartialEq, Eq)]
enum Item {
    /// An element, and whether all of its spaces are a part of the content.
    Element { id: usize, keeps_spaces: bool },
    /// A text without the comments inside it. The identifier belongs to its first part.
    Text { id: usize, text: String },
}

impl Item {
    const fn id(&self) -> usize {
        match self {
            Self::Element { id, .. } | Self::Text { id, .. } => *id,
        }
    }
}

/// One of the two texts.
#[derive(Clone, Copy)]
struct Side<'a> {
    tree: &'a Tree<'a>,
}

impl<'a> Side<'a> {
    const fn new(tree: &'a Tree<'a>) -> Self {
        Self { tree }
    }

    fn root(self) -> Item {
        let id = self.tree.root();
        Item::Element {
            id,
            keeps_spaces: self.keeps_spaces(id, false),
        }
    }

    /// Returns whether the attribute `xml:space` keeps the spaces of an element. The
    /// attribute also applies to the elements inside.
    fn keeps_spaces(self, id: usize, is_kept_outside: bool) -> bool {
        let attributes = self.tree.element(id).map(|element| &element.attributes);
        let mut attributes = attributes.into_iter().flatten();
        let space = attributes.find(|attribute| attribute.name == "xml:space");
        space.map_or(is_kept_outside, |space| space.value == "preserve")
    }

    /// Returns the elements and the texts directly inside an element.
    fn items(self, id: usize, keeps_spaces: bool) -> Vec<Item> {
        let is_structure = !keeps_spaces && inside(self.tree, id) == Inside::Structure;
        let mut items = Vec::new();
        for child in self.tree.children(id) {
            match &self.tree.nodes[child].kind {
                XmlKind::Element(_) => items.push(Item::Element {
                    id: child,
                    keeps_spaces: self.keeps_spaces(child, keeps_spaces),
                }),
                XmlKind::Text(_) | XmlKind::CData(_) if !is_structure => {
                    let more = self.tree.text(child);
                    if let Some(Item::Text { text, .. }) = items.last_mut() {
                        text.push_str(&more);
                    } else if !more.is_empty() {
                        items.push(Item::Text {
                            id: child,
                            text: more,
                        });
                    }
                }
                _ => {}
            }
        }
        items
    }

    /// Returns the steps of XPath to the nodes directly inside an element. Each step has a
    /// position, because the other side can have another number of nodes.
    fn steps(self, id: usize) -> HashMap<usize, String> {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        let mut steps = HashMap::new();
        let mut is_after_text = false;
        for child in self.tree.children(id) {
            let is_text = matches!(
                self.tree.nodes[child].kind,
                XmlKind::Text(_) | XmlKind::CData(_)
            );
            let is_element = self.tree.element(child).is_some();
            // XPath sees a text and the CDATA section after it as one node.
            if is_element || is_text && !is_after_text {
                let name = self.node_name(child);
                let count = counts.entry(name).or_insert(0);
                *count += 1;
                steps.insert(child, format!("{name}[{count}]"));
            }
            is_after_text = is_text;
        }
        steps
    }

    fn node_name(self, id: usize) -> &'a str {
        self.tree
            .element(id)
            .map_or("text()", |element| element.name)
    }

    fn name(self, item: &Item) -> &'a str {
        self.node_name(item.id())
    }

    /// Returns the start of an item. A text has quotes, so its spaces are visible.
    fn preview(self, item: &Item) -> String {
        match item {
            Item::Text { text, .. } => preview(text),
            Item::Element { id, .. } => {
                let source = &self.tree.source[self.tree.nodes[*id].span.clone()];
                let mut characters = source.chars();
                let start = characters.by_ref().take(json::MAX_PREVIEW);
                let mut start: String = start
                    .map(|c| if c.is_control() { ' ' } else { c })
                    .collect();
                if characters.next().is_some() {
                    start.push('\u{2026}');
                }
                start
            }
        }
    }
}

fn preview(text: &str) -> String {
    json::preview(&Kind::text(text).into())
}

struct Comparison<'a> {
    left: Side<'a>,
    right: Side<'a>,
    control: &'a Control,
    /// The steps to the current element of the left side.
    path: Vec<String>,
    result: Differences,
}

impl<'a> Comparison<'a> {
    /// Adds a difference at a step inside the current element.
    fn add(&mut self, change: Change, step: Option<&str>, values: impl FnOnce() -> [String; 2]) {
        self.result.add(change, || {
            let steps = self.path.iter().map(String::as_str).chain(step);
            let location = steps.flat_map(|step| ["/", step]).collect();
            let [left, right] = values();
            [location, left, right]
        });
    }

    /// Compares two items with a common place. The last step of the path belongs to them.
    fn pair(&mut self, left: &Item, right: &Item) -> Result<(), Problem> {
        match (left, right) {
            (
                Item::Element { id, keeps_spaces },
                Item::Element {
                    id: other,
                    keeps_spaces: other_keeps_spaces,
                },
            ) if self.left.name(left) == self.right.name(right) => {
                self.attributes(*id, *other);
                let items = self.left.items(*id, *keeps_spaces);
                let others = self.right.items(*other, *other_keeps_spaces);
                self.items((*id, &items), (*other, &others))
            }
            _ => {
                if !self.is_equal(left, right)? {
                    let (side, other) = (self.left, self.right);
                    self.add(Change::Changed, None, || {
                        [side.preview(left), other.preview(right)]
                    });
                }
                Ok(())
            }
        }
    }

    fn attributes(&mut self, left: usize, right: usize) {
        let (left, right) = (
            attributes(self.left.tree.element(left)),
            attributes(self.right.tree.element(right)),
        );
        let value = |attribute: &Attribute| decode_attribute(attribute.value).into_owned();
        for attribute in left {
            let step = format!("@{}", attribute.name);
            let text = value(attribute);
            match find(right, attribute.name).map(value) {
                Some(other) if other == text => {}
                Some(other) => self.add(Change::Changed, Some(&step), || {
                    [preview(&text), preview(&other)]
                }),
                None => self.add(Change::Removed, Some(&step), || {
                    [preview(&text), String::new()]
                }),
            }
        }
        for attribute in right {
            if find(left, attribute.name).is_none() {
                let step = format!("@{}", attribute.name);
                self.add(Change::Added, Some(&step), || {
                    [String::new(), preview(&value(attribute))]
                });
            }
        }
    }

    /// Compares the insides of two elements. The equal items at both ends do not count. Of the
    /// others, the next two items with the same name have a common place.
    fn items(
        &mut self,
        (id, left): (usize, &[Item]),
        (other, right): (usize, &[Item]),
    ) -> Result<(), Problem> {
        let shorter = left.len().min(right.len());
        let mut start = 0;
        while start < shorter && self.is_equal(&left[start], &right[start])? {
            start += 1;
        }
        let mut end = 0;
        while end < shorter - start
            && self.is_equal(&left[left.len() - 1 - end], &right[right.len() - 1 - end])?
        {
            end += 1;
        }
        let mut left = &left[start..left.len() - end];
        let mut right = &right[start..right.len() - end];
        if left.is_empty() && right.is_empty() {
            return Ok(());
        }
        let (steps, other_steps) = (self.left.steps(id), self.right.steps(other));
        let step = |steps: &HashMap<usize, String>, item: &Item| {
            steps.get(&item.id()).cloned().unwrap_or_default()
        };
        while !left.is_empty() || !right.is_empty() {
            self.control.check()?;
            let (side, other_side) = (self.left, self.right);
            let (removed, added) = self.distance(left, right);
            for item in &left[..removed] {
                self.add(Change::Removed, Some(&step(&steps, item)), || {
                    [side.preview(item), String::new()]
                });
            }
            for item in &right[..added] {
                self.add(Change::Added, Some(&step(&other_steps, item)), || {
                    [String::new(), other_side.preview(item)]
                });
            }
            left = &left[removed..];
            right = &right[added..];
            if let ([item, more @ ..], [partner, others @ ..]) = (left, right) {
                self.path.push(step(&steps, item));
                self.pair(item, partner)?;
                self.path.pop();
                (left, right) = (more, others);
            }
        }
        Ok(())
    }

    /// Returns the numbers of items on both sides before the next two items with a common
    /// place.
    fn distance(&self, left: &[Item], right: &[Item]) -> (usize, usize) {
        let (Some(first), Some(other)) = (left.first(), right.first()) else {
            return (left.len(), right.len());
        };
        let (name, other) = (self.left.name(first), self.right.name(other));
        if name == other {
            return (0, 0);
        }
        let mut near = left.iter().take(MAX_DISTANCE);
        let removed = near.position(|item| self.left.name(item) == other);
        let mut near = right.iter().take(MAX_DISTANCE);
        let added = near.position(|item| self.right.name(item) == name);
        match (removed, added) {
            (Some(removed), Some(added)) if added < removed => (0, added),
            (Some(removed), _) => (removed, 0),
            (None, Some(added)) => (0, added),
            (None, None) => (0, 0),
        }
    }

    fn is_equal(&self, left: &Item, right: &Item) -> Result<bool, Problem> {
        match (left, right) {
            (Item::Text { text, .. }, Item::Text { text: other, .. }) => Ok(text == other),
            (
                Item::Element { id, keeps_spaces },
                Item::Element {
                    id: other,
                    keeps_spaces: other_keeps_spaces,
                },
            ) => {
                self.control.check()?;
                if self.left.name(left) != self.right.name(right)
                    || !has_same_attributes(
                        attributes(self.left.tree.element(*id)),
                        attributes(self.right.tree.element(*other)),
                    )
                {
                    return Ok(false);
                }
                let items = self.left.items(*id, *keeps_spaces);
                let others = self.right.items(*other, *other_keeps_spaces);
                if items.len() != others.len() {
                    return Ok(false);
                }
                for (item, other) in items.iter().zip(&others) {
                    if !self.is_equal(item, other)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            _ => Ok(false),
        }
    }
}

fn attributes<'a, 'b>(element: Option<&'b Element<'a>>) -> &'b [Attribute<'a>] {
    element.map_or(&[], |element| &element.attributes)
}

fn find<'a, 'b>(attributes: &'b [Attribute<'a>], name: &str) -> Option<&'b Attribute<'a>> {
    attributes.iter().find(|attribute| attribute.name == name)
}

/// Compares the attributes. An element has each name only once.
fn has_same_attributes(left: &[Attribute], right: &[Attribute]) -> bool {
    left.len() == right.len()
        && left.iter().all(|attribute| {
            find(right, attribute.name).is_some_and(|other| {
                decode_attribute(attribute.value) == decode_attribute(other.value)
            })
        })
}
