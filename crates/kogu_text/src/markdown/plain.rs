//! The text and the headings of a Markdown document.

use comrak::{
    Anchorizer, Node,
    arena_tree::NodeEdge,
    nodes::{ListType, NodeValue},
};

/// The number of spaces before an entry inside another entry.
const INDENT: usize = 2;

/// Builds a text without the signs of Markdown.
#[derive(Default)]
struct Writer {
    text: String,
    /// The open lists, with the number of the next entry in an ordered list.
    lists: Vec<Option<usize>>,
    /// The number of open links. The text of a link starts at the byte.
    links: Vec<usize>,
}

impl Writer {
    /// Ends the present line, and adds empty lines.
    fn end_block(&mut self, line_ends: usize) {
        if self.text.is_empty() {
            return;
        }
        let present = self.text.len() - self.text.trim_end_matches('\n').len();
        let missing = line_ends.saturating_sub(present);
        self.text.push_str(&"\n".repeat(missing));
    }

    fn start(&mut self, node: Node<'_>) {
        match &node.data.borrow().value {
            NodeValue::Text(text) => self.text.push_str(text),
            NodeValue::Code(code) => self.text.push_str(&code.literal),
            NodeValue::CodeBlock(code) => self.text.push_str(&code.literal),
            NodeValue::SoftBreak | NodeValue::LineBreak => {
                self.text.push('\n');
                self.text.push_str(&" ".repeat(self.lists.len() * INDENT));
            }
            NodeValue::HtmlInline(html) if is_line_break(html) => self.text.push('\n'),
            NodeValue::List(list) => {
                self.end_block(1);
                let is_ordered = list.list_type == ListType::Ordered;
                self.lists.push(is_ordered.then_some(list.start));
            }
            NodeValue::Item(_) => {
                let sign = match self.lists.last_mut() {
                    Some(Some(number)) => {
                        let sign = format!("{number}. ");
                        *number += 1;
                        sign
                    }
                    _ => "- ".to_owned(),
                };
                self.push_item(&sign);
            }
            NodeValue::TaskItem(task) => {
                let sign = if task.symbol.is_some() {
                    "[x] "
                } else {
                    "[ ] "
                };
                self.push_item(sign);
            }
            NodeValue::TableCell if node.previous_sibling().is_some() => self.text.push('\t'),
            NodeValue::Link(_) | NodeValue::Image(_) => self.links.push(self.text.len()),
            NodeValue::FootnoteReference(note) => {
                self.text.push_str(&format!("[{}]", note.name));
            }
            NodeValue::FootnoteDefinition(note) => {
                self.end_block(2);
                self.text.push_str(&format!("[{}] ", note.name));
            }
            _ => {}
        }
    }

    fn push_item(&mut self, sign: &str) {
        self.end_block(1);
        let indent = self.lists.len().saturating_sub(1) * INDENT;
        self.text.push_str(&" ".repeat(indent));
        self.text.push_str(sign);
    }

    fn end(&mut self, node: Node<'_>) {
        match &node.data.borrow().value {
            NodeValue::Paragraph | NodeValue::Heading(_) | NodeValue::CodeBlock(_) => {
                self.end_block(if is_in_tight_list(node) { 1 } else { 2 });
            }
            NodeValue::List(_) => {
                self.lists.pop();
                self.end_block(if self.lists.is_empty() { 2 } else { 1 });
            }
            NodeValue::TableRow(_) => self.end_block(1),
            NodeValue::Table(_) => self.end_block(2),
            NodeValue::Link(link) => {
                let start = self.links.pop().unwrap_or(self.text.len());
                let url = &link.url;
                let is_shown = self.text[start..].contains(url.trim_start_matches("mailto:"));
                if !url.is_empty() && !url.starts_with('#') && !is_shown {
                    self.text.push_str(&format!(" ({url})"));
                }
            }
            NodeValue::Image(_) => {
                self.links.pop();
            }
            _ => {}
        }
    }
}

fn is_line_break(html: &str) -> bool {
    let name = html.trim_matches(['<', '>', '/', ' ']);
    name.eq_ignore_ascii_case("br")
}

/// Returns whether a paragraph is in a list without empty lines between the entries.
fn is_in_tight_list(node: Node<'_>) -> bool {
    let list = node.parent().and_then(|item| item.parent());
    list.is_some_and(
        |list| matches!(&list.data.borrow().value, NodeValue::List(list) if list.tight),
    )
}

/// Returns the text of a document without the signs of Markdown.
pub fn text(root: Node<'_>) -> String {
    let mut writer = Writer::default();
    for edge in root.traverse() {
        match edge {
            NodeEdge::Start(node) => writer.start(node),
            NodeEdge::End(node) => writer.end(node),
        }
    }
    let length = writer.text.trim_end().len();
    writer.text.truncate(length);
    if length > 0 {
        writer.text.push('\n');
    }
    writer.text
}

/// A heading of a document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    /// The level from 1 to 6.
    pub level: usize,
    pub text: String,
    /// The part of a link after the `#`.
    pub anchor: String,
}

/// Returns the headings of a document with the anchors that GitHub creates.
pub fn headings(root: Node<'_>) -> Vec<Heading> {
    let mut anchorizer = Anchorizer::new();
    let headings = root.descendants().filter_map(|node| {
        let NodeValue::Heading(heading) = &node.data.borrow().value else {
            return None;
        };
        let text = node.collect_text();
        Some(Heading {
            level: usize::from(heading.level),
            anchor: anchorizer.anchorize(&text),
            text,
        })
    });
    headings.collect()
}

/// Returns a list of links to the headings.
pub fn contents(headings: &[Heading]) -> String {
    let highest = headings.iter().map(|heading| heading.level).min();
    let highest = highest.unwrap_or_default();
    let lines = headings.iter().map(|heading| {
        let indent = " ".repeat((heading.level - highest) * INDENT);
        let text = escape(&heading.text);
        format!("{indent}- [{text}](#{})\n", heading.anchor)
    });
    lines.collect()
}

/// Escapes the signs that have a meaning in the text of a link.
fn escape(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    for character in text.chars() {
        if matches!(character, '\\' | '[' | ']' | '*' | '_' | '`' | '<' | '&') {
            result.push('\\');
        }
        result.push(character);
    }
    result
}
