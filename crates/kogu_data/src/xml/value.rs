//! Converts XML to a value of the common model, and back.

use std::collections::HashMap;

use super::{
    format::is_space,
    tree::{Tree, XmlKind, decode, is_character, is_name_part, is_name_start},
};
use crate::{
    output::{Output, Style},
    value::{Kind, Member, Node, NotFinite},
};

/// The start of a key for an attribute.
const ATTRIBUTE: char = '@';
/// The key for the text of an element that also has attributes or elements.
const TEXT: &str = "#text";
/// The name of the root element if the value has no name for it.
const ROOT: &str = "root";
/// The name of the elements of a list in a list.
const ITEM: &str = "item";

/// What a value of the common model does not contain.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lost {
    /// The number of comments.
    pub comments: usize,
    /// The number of processing instructions, declarations, and document types.
    pub instructions: usize,
    /// The number of elements with a text between other elements.
    pub mixed: usize,
}

/// Returns the value of a tree. An attribute has a key with an at sign, and all values are
/// texts. An element that occurs several times becomes a list.
pub fn to_node(tree: &Tree) -> (Node, Lost) {
    let mut lost = Lost::default();
    for node in &tree.nodes {
        match &node.kind {
            XmlKind::Comment(_) => lost.comments += 1,
            // The declaration has no information about the content.
            XmlKind::Instruction(target, _) if *target == "xml" => {}
            XmlKind::Instruction(..) | XmlKind::Doctype => lost.instructions += 1,
            _ => {}
        }
    }
    let root = tree.root();
    let name = tree.element(root).map_or(ROOT, |element| element.name);
    let member = member(name, tree, root, element(tree, root, &mut lost));
    let node = Node {
        kind: Kind::Map(vec![member]),
        span: 0..tree.source.len(),
    };
    (node, lost)
}

fn member(name: &str, tree: &Tree, id: usize, value: Node) -> Member {
    let start = tree.nodes[id].span.start + 1;
    Member {
        key: name.to_owned(),
        key_span: start..start + name.len(),
        value,
    }
}

fn element(tree: &Tree, id: usize, lost: &mut Lost) -> Node {
    let span = tree.nodes[id].span.clone();
    let Some(element) = tree.element(id) else {
        return Kind::Null.into();
    };
    let mut members: Vec<Member> = Vec::new();
    for attribute in &element.attributes {
        members.push(Member {
            key: format!("{ATTRIBUTE}{}", attribute.name),
            key_span: attribute.span.start..attribute.span.start + attribute.name.len(),
            value: Node {
                kind: Kind::text(decode(attribute.value).replace(['\n', '\t'], " ")),
                span: attribute.span.clone(),
            },
        });
    }
    let mut texts: Vec<String> = Vec::new();
    let mut positions: HashMap<&str, usize> = HashMap::new();
    let mut has_elements = false;
    for child in tree.children(id) {
        let node = &tree.nodes[child];
        match &node.kind {
            XmlKind::Element(inner) => {
                has_elements = true;
                let value = self::element(tree, child, lost);
                match positions.get(inner.name) {
                    Some(position) => add_to_list(&mut members[*position].value, value),
                    None => {
                        positions.insert(inner.name, members.len());
                        members.push(member(inner.name, tree, child, value));
                    }
                }
            }
            XmlKind::Text(_) | XmlKind::CData(_) => texts.push(tree.text(child)),
            _ => {}
        }
    }
    let text = if has_elements {
        let parts: Vec<_> = texts.iter().map(|text| text.trim()).collect();
        let parts: Vec<_> = parts.into_iter().filter(|text| !text.is_empty()).collect();
        lost.mixed += usize::from(!parts.is_empty());
        parts.join(" ")
    } else {
        texts.concat()
    };
    if members.is_empty() {
        let kind = Kind::Text(text);
        return Node { kind, span };
    }
    if !text.is_empty() && (has_elements || !is_space(&text)) {
        members.push(Member::new(TEXT, Kind::Text(text)));
    }
    let kind = Kind::Map(members);
    Node { kind, span }
}

/// Adds an element with the same name. The first one becomes a list.
fn add_to_list(known: &mut Node, value: Node) {
    // Only this function creates a list, because an element is a text or a map.
    if let Kind::List(items) = &mut known.kind {
        items.push(value);
        return;
    }
    let span = known.span.clone();
    let first = std::mem::replace(known, Kind::Null.into());
    *known = Node {
        kind: Kind::List(vec![first, value]),
        span,
    };
}

/// What XML cannot contain.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Changed {
    /// The number of null values that became an empty element.
    pub nulls: usize,
    /// The number of keys that needed another name.
    pub names: usize,
    /// The number of lists without an element. XML has no sign for them.
    pub empty_lists: usize,
    /// The number of characters that XML does not permit.
    pub characters: usize,
}

/// Writes a value as XML with a declaration.
pub fn write(node: &Node, style: Style) -> (Output, Changed) {
    let mut writer = Writer {
        style,
        output: Output::default(),
        changed: Changed::default(),
    };
    writer
        .output
        .push("<?xml version=\"1.0\" encoding=\"UTF-8\"?>");
    let (name, value) = match &node.kind {
        Kind::Map(members) => match members.as_slice() {
            [member] if is_root(member) => (member.key.as_str(), &member.value),
            _ => (ROOT, node),
        },
        _ => (ROOT, node),
    };
    writer.output.line(style, 0);
    writer.element(name, value, 0);
    writer.output.line(style, 0);
    (writer.output, writer.changed)
}

fn is_root(member: &Member) -> bool {
    !matches!(member.value.kind, Kind::List(_))
        && !member.key.starts_with(ATTRIBUTE)
        && member.key != TEXT
}

struct Writer {
    style: Style,
    output: Output,
    changed: Changed,
}

impl Writer {
    fn element(&mut self, name: &str, node: &Node, level: usize) {
        if self.output.is_full {
            return;
        }
        let name = self.name(name);
        self.output.push("<");
        self.output.push(&name);
        match &node.kind {
            Kind::Null => {
                self.changed.nulls += 1;
                self.output.push("/>");
                return;
            }
            Kind::Map(members) => {
                if self.map(members, level) {
                    return;
                }
            }
            Kind::List(items) => {
                self.output.push(">");
                for item in items {
                    self.output.line(self.style, level + 1);
                    self.element(ITEM, item, level + 1);
                }
                if items.is_empty() {
                    self.changed.empty_lists += 1;
                } else {
                    self.output.line(self.style, level);
                }
            }
            _ => {
                self.output.push(">");
                let text = self.text(&scalar(node), false);
                self.output.push(&text);
            }
        }
        self.output.push("</");
        self.output.push(&name);
        self.output.push(">");
    }

    /// Writes the attributes and the inside of an element. Returns whether the element has
    /// its end already.
    fn map(&mut self, members: &[Member], level: usize) -> bool {
        let is_attribute = |member: &Member| {
            member.key.len() > 1
                && member.key.starts_with(ATTRIBUTE)
                && !matches!(member.value.kind, Kind::List(_) | Kind::Map(_))
        };
        let is_text = |member: &Member| {
            member.key == TEXT && !matches!(member.value.kind, Kind::List(_) | Kind::Map(_))
        };
        for member in members.iter().filter(|member| is_attribute(member)) {
            let name = self.name(&member.key[ATTRIBUTE.len_utf8()..]);
            let text = self.text(&scalar(&member.value), true);
            self.output.push(&format!(" {name}=\"{text}\""));
        }
        let mut inner = members
            .iter()
            .filter(|member| !is_attribute(member))
            .peekable();
        if inner.peek().is_none() {
            self.output.push("/>");
            return true;
        }
        self.output.push(">");
        let text = members.iter().find(|member| is_text(member));
        if let Some(member) = text {
            let text = self.text(&scalar(&member.value), false);
            self.output.push(&text);
        }
        // A space next to a text would become a part of the text.
        let style = if text.is_some() {
            Style::Compact
        } else {
            self.style
        };
        let style = std::mem::replace(&mut self.style, style);
        let mut has_line = false;
        for member in inner.filter(|member| !is_text(member)) {
            match &member.value.kind {
                Kind::List(items) if items.is_empty() => self.changed.empty_lists += 1,
                Kind::List(items) => {
                    for item in items {
                        self.output.line(self.style, level + 1);
                        self.element(&member.key, item, level + 1);
                    }
                    has_line = true;
                }
                _ => {
                    self.output.line(self.style, level + 1);
                    self.element(&member.key, &member.value, level + 1);
                    has_line = true;
                }
            }
        }
        if has_line {
            self.output.line(self.style, level);
        }
        self.style = style;
        false
    }

    /// Returns a key as a name of XML.
    fn name(&mut self, key: &str) -> String {
        let mut name: String = key
            .chars()
            .map(|c| if is_name_part(c) { c } else { '_' })
            .collect();
        if !name.starts_with(is_name_start) {
            name.insert(0, '_');
        }
        self.changed.names += usize::from(name != key);
        name
    }

    /// Returns a text with escapes.
    fn text(&mut self, text: &str, is_attribute: bool) -> String {
        let mut result = String::with_capacity(text.len());
        for character in text.chars() {
            match character {
                '&' => result.push_str("&amp;"),
                '<' => result.push_str("&lt;"),
                '>' => result.push_str("&gt;"),
                '\r' => result.push_str("&#13;"),
                '"' if is_attribute => result.push_str("&quot;"),
                '\n' if is_attribute => result.push_str("&#10;"),
                '\t' if is_attribute => result.push_str("&#9;"),
                c if is_character(c) => result.push(c),
                _ => {
                    self.changed.characters += 1;
                    result.push(char::REPLACEMENT_CHARACTER);
                }
            }
        }
        result
    }
}

/// Returns the text of a simple value. The numbers have the names of XML Schema.
fn scalar(node: &Node) -> String {
    match &node.kind {
        Kind::Bool(value) => value.to_string(),
        Kind::Number(text) | Kind::Text(text) | Kind::Date(text) => text.clone(),
        Kind::NotFinite(number) => match number {
            NotFinite::Infinity => "INF",
            NotFinite::NegativeInfinity => "-INF",
            NotFinite::Nan => "NaN",
        }
        .to_owned(),
        Kind::Null | Kind::List(_) | Kind::Map(_) => String::new(),
    }
}
