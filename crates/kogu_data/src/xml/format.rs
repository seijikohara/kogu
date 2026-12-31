//! Formats XML without a change of its texts.

use super::tree::{Attribute, Element, Tree, XmlKind, normalize_lines};
use crate::output::{Output, Style};

/// A formatted XML text.
#[derive(Debug)]
pub struct Formatted {
    /// The text.
    pub output: Output,
    /// The number of elements that keep a space between two elements in the same line. The
    /// space can be a part of a sentence.
    pub kept_spaces: usize,
}

/// Formats a tree. Only a space with a line break between two elements changes.
pub fn format(tree: &Tree, style: Style, sorts_attributes: bool) -> Formatted {
    let mut writer = Writer {
        tree,
        style,
        sorts_attributes,
        output: Output::default(),
        kept_spaces: 0,
    };
    for id in tree.children(0) {
        writer.node(id, 0);
        if style != Style::Compact {
            writer.output.push("\n");
        }
    }
    Formatted {
        output: writer.output,
        kept_spaces: writer.kept_spaces,
    }
}

/// Returns a node as its source has it, with one space between the attributes.
pub fn inline(tree: &Tree, id: usize) -> String {
    let mut writer = Writer {
        tree,
        style: Style::Compact,
        sorts_attributes: false,
        output: Output::default(),
        kept_spaces: 0,
    };
    writer.exact(id);
    writer.output.text
}

/// How the inside of an element can change.
#[derive(PartialEq, Eq)]
enum Inside {
    /// The element has nothing inside.
    Empty,
    /// Only elements, comments, and instructions are inside. Each gets its own line.
    Structure,
    /// The spaces are a part of the content.
    Text,
}

struct Writer<'a> {
    tree: &'a Tree<'a>,
    style: Style,
    sorts_attributes: bool,
    output: Output,
    kept_spaces: usize,
}

impl Writer<'_> {
    fn node(&mut self, id: usize, level: usize) {
        let Some(element) = self.tree.element(id) else {
            self.exact(id);
            return;
        };
        match self.inside(id, element) {
            Inside::Empty | Inside::Text => self.exact(id),
            Inside::Structure => {
                self.start_tag(element);
                for child in self.tree.children(id) {
                    if self.output.is_full {
                        return;
                    }
                    if !matches!(self.tree.nodes[child].kind, XmlKind::Text(_)) {
                        self.output.line(self.style, level + 1);
                        self.node(child, level + 1);
                    }
                }
                self.output.line(self.style, level);
                self.end_tag(element);
            }
        }
    }

    fn inside(&mut self, id: usize, element: &Element) -> Inside {
        let mut result = Inside::Empty;
        let mut has_only_text = true;
        let mut has_space = false;
        for child in self.tree.children(id) {
            match &self.tree.nodes[child].kind {
                XmlKind::Text(text) if is_space(text) => {
                    has_space |= !text.contains(['\n', '\r']);
                }
                XmlKind::Text(_) | XmlKind::CData(_) => return Inside::Text,
                _ => has_only_text = false,
            }
            result = Inside::Structure;
        }
        let keeps_spaces = element
            .attributes
            .iter()
            .any(|attribute| attribute.name == "xml:space" && attribute.value == "preserve");
        if result == Inside::Empty || !(has_only_text || has_space || keeps_spaces) {
            return result;
        }
        self.kept_spaces += usize::from(has_space && !has_only_text);
        Inside::Text
    }

    /// Writes a node with all of its spaces.
    fn exact(&mut self, id: usize) {
        if self.output.is_full {
            return;
        }
        let Some(element) = self.tree.element(id) else {
            let span = self.tree.nodes[id].span.clone();
            let text = self.tree.source.get(span).unwrap_or_default();
            self.output.push(&normalize_lines(text));
            return;
        };
        self.start_tag(element);
        for child in self.tree.children(id) {
            self.exact(child);
        }
        self.end_tag(element);
    }

    fn start_tag(&mut self, element: &Element) {
        self.output.push("<");
        self.output.push(element.name);
        let mut attributes: Vec<&Attribute> = element.attributes.iter().collect();
        if self.sorts_attributes {
            attributes.sort_by_key(|attribute| attribute.name);
        }
        for attribute in attributes {
            let quote = if attribute.value.contains('"') {
                "'"
            } else {
                "\""
            };
            self.output.push(" ");
            self.output.push(attribute.name);
            self.output.push("=");
            self.output.push(quote);
            self.output.push(&normalize_lines(attribute.value));
            self.output.push(quote);
        }
        self.output
            .push(if element.is_empty_tag { "/>" } else { ">" });
    }

    fn end_tag(&mut self, element: &Element) {
        if !element.is_empty_tag {
            self.output.push("</");
            self.output.push(element.name);
            self.output.push(">");
        }
    }
}

/// Returns whether a text has only the characters that XML treats as a space.
pub fn is_space(text: &str) -> bool {
    text.chars().all(|c| matches!(c, ' ' | '\t' | '\r' | '\n'))
}
