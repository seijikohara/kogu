//! Reads XML into a tree that keeps the source.
//!
//! The reader checks that the text is well-formed, <https://www.w3.org/TR/xml/>. It never
//! reads an external entity, and it does not expand the entities of a document type.

use std::{borrow::Cow, collections::HashSet, ops::Range};

use kogu_tool::{Control, Problem};

use crate::value::MAX_DEPTH;

/// The entities that each XML text can use.
const PREDEFINED: &[(&str, &str)] = &[
    ("amp", "&"),
    ("lt", "<"),
    ("gt", ">"),
    ("quot", "\""),
    ("apos", "'"),
];

/// The nodes of an XML text in the order of the source. The first one is the document.
#[derive(Debug)]
pub struct Tree<'a> {
    /// The text.
    pub source: &'a str,
    /// The nodes. The position of a node is its identifier.
    pub nodes: Vec<XmlNode<'a>>,
}

/// A node.
#[derive(Debug)]
pub struct XmlNode<'a> {
    /// The node around the node. The document is its own parent.
    pub parent: usize,
    /// The identifier after the last node inside the node.
    pub end: usize,
    /// The bytes in the source.
    pub span: Range<usize>,
    /// The type and the content.
    pub kind: XmlKind<'a>,
}

/// The type of a node.
#[derive(Debug)]
pub enum XmlKind<'a> {
    /// The document.
    Document,
    /// An element.
    Element(Element<'a>),
    /// A text with its entities.
    Text(&'a str),
    /// The text of a CDATA section.
    CData(&'a str),
    /// The text of a comment.
    Comment(&'a str),
    /// The target and the text of a processing instruction, or the XML declaration.
    Instruction(&'a str, &'a str),
    /// The document type.
    Doctype,
}

/// The start of an element.
#[derive(Debug)]
pub struct Element<'a> {
    /// The name with its prefix.
    pub name: &'a str,
    /// The attributes.
    pub attributes: Vec<Attribute<'a>>,
    /// Whether the source has only one tag, such as `<a/>`.
    pub is_empty_tag: bool,
}

/// An attribute.
#[derive(Debug)]
pub struct Attribute<'a> {
    /// The name with its prefix.
    pub name: &'a str,
    /// The value with its entities and without quotes.
    pub value: &'a str,
    /// The bytes in the source.
    pub span: Range<usize>,
}

impl<'a> Tree<'a> {
    /// Returns the nodes directly inside a node.
    pub fn children(&self, id: usize) -> impl Iterator<Item = usize> + '_ {
        let end = self.nodes[id].end;
        let mut next = id + 1;
        std::iter::from_fn(move || {
            let child = next;
            (child < end).then(|| {
                next = self.nodes[child].end;
                child
            })
        })
    }

    /// Returns the element of a node.
    pub fn element(&self, id: usize) -> Option<&Element<'a>> {
        match &self.nodes[id].kind {
            XmlKind::Element(element) => Some(element),
            _ => None,
        }
    }

    /// Returns the element that contains all others.
    pub fn root(&self) -> usize {
        self.children(0)
            .find(|id| self.element(*id).is_some())
            .unwrap_or_default()
    }

    /// Returns the text of a node and of all nodes inside it.
    pub fn text(&self, id: usize) -> String {
        self.nodes[id..self.nodes[id].end]
            .iter()
            .map(|node| match &node.kind {
                XmlKind::Text(text) => decode(text),
                XmlKind::CData(text) => normalize_lines(text),
                _ => Cow::Borrowed(""),
            })
            .collect()
    }
}

/// Replaces the line breaks of Windows. Each reader of XML does the step.
pub fn normalize_lines(text: &str) -> Cow<'_, str> {
    if text.contains('\r') {
        Cow::Owned(text.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        Cow::Borrowed(text)
    }
}

/// Replaces the predefined entities and the numbers of characters. Other entities stay.
pub fn decode(text: &str) -> Cow<'_, str> {
    let text = normalize_lines(text);
    if !text.contains('&') {
        return text;
    }
    let mut result = String::with_capacity(text.len());
    let mut rest = text.as_ref();
    while let Some(start) = rest.find('&') {
        result.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest.find(';').map_or(rest.len(), |end| end + 1);
        let name = rest[1..end].trim_end_matches(';');
        match resolve(name) {
            Some(character) => result.push(character),
            None => result.push_str(&rest[..end]),
        }
        rest = &rest[end..];
    }
    Cow::Owned(result + rest)
}

/// Returns the value of an attribute. A line break or a tab is a space, and a character with a
/// number stays, <https://www.w3.org/TR/xml/#AVNormalize>.
pub fn decode_attribute(value: &str) -> Cow<'_, str> {
    if value.contains(['\n', '\r', '\t']) {
        let value = normalize_lines(value).replace(['\n', '\t'], " ");
        Cow::Owned(decode(&value).into_owned())
    } else {
        decode(value)
    }
}

fn resolve(name: &str) -> Option<char> {
    if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix('x') {
            Some(digits) => u32::from_str_radix(digits, 16),
            None => number.parse(),
        };
        return code
            .ok()
            .and_then(char::from_u32)
            .filter(|c| is_character(*c));
    }
    let (_, text) = PREDEFINED.iter().find(|(known, _)| *known == name)?;
    text.chars().next()
}

/// Returns whether XML 1.0 permits a character.
pub fn is_character(character: char) -> bool {
    matches!(character, '\t' | '\n' | '\r' | ' '..) && !matches!(character, '\u{fffe}' | '\u{ffff}')
}

/// Returns whether a name can start with a character.
pub fn is_name_start(character: char) -> bool {
    matches!(character,
        ':' | '_' | 'A'..='Z' | 'a'..='z' | '\u{c0}'..='\u{d6}' | '\u{d8}'..='\u{f6}'
        | '\u{f8}'..='\u{2ff}' | '\u{370}'..='\u{37d}' | '\u{37f}'..='\u{1fff}'
        | '\u{200c}'..='\u{200d}' | '\u{2070}'..='\u{218f}' | '\u{2c00}'..='\u{2fef}'
        | '\u{3001}'..='\u{d7ff}' | '\u{f900}'..='\u{fdcf}' | '\u{fdf0}'..='\u{fffd}'
        | '\u{10000}'..='\u{effff}')
}

/// Returns whether a name can contain a character.
pub fn is_name_part(character: char) -> bool {
    is_name_start(character)
        || matches!(character, '-' | '.' | '0'..='9' | '\u{b7}' | '\u{300}'..='\u{36f}'
            | '\u{203f}'..='\u{2040}')
}

/// Reads an XML text.
///
/// # Errors
///
/// Returns a problem with the place of the first error.
pub fn read<'a>(source: &'a str, control: &Control) -> Result<Tree<'a>, Problem> {
    let start = if source.starts_with('\u{feff}') { 3 } else { 0 };
    let mut reader = Reader {
        source,
        position: start,
        nodes: vec![XmlNode {
            parent: 0,
            end: 0,
            span: 0..source.len(),
            kind: XmlKind::Document,
        }],
        open: vec![0],
        has_root: false,
        entities: HashSet::new(),
        has_external_type: false,
    };
    while reader.position < source.len() {
        control.check()?;
        reader.node()?;
    }
    reader.finish()
}

struct Reader<'a> {
    source: &'a str,
    position: usize,
    nodes: Vec<XmlNode<'a>>,
    /// The identifiers of the open elements. The first one is the document.
    open: Vec<usize>,
    has_root: bool,
    /// The names of the entities in the document type.
    entities: HashSet<&'a str>,
    /// Whether the document type refers to a file. The file can declare more entities.
    has_external_type: bool,
}

impl<'a> Reader<'a> {
    fn rest(&self) -> &'a str {
        self.source.get(self.position..).unwrap_or_default()
    }

    /// Returns the text up to a sign, and moves behind the sign.
    fn until(&mut self, skip: usize, sign: &str) -> Option<&'a str> {
        let rest = self.rest().get(skip..)?;
        let length = rest.find(sign)?;
        self.position += skip + length + sign.len();
        Some(&rest[..length])
    }

    fn add(&mut self, start: usize, kind: XmlKind<'a>) -> usize {
        let id = self.nodes.len();
        self.nodes.push(XmlNode {
            parent: self.open.last().copied().unwrap_or_default(),
            end: id + 1,
            span: start..self.position,
            kind,
        });
        id
    }

    fn is_outside(&self) -> bool {
        self.open.len() == 1
    }

    fn node(&mut self) -> Result<(), Problem> {
        let start = self.position;
        let rest = self.rest();
        if rest.starts_with("<!--") {
            self.comment(start)
        } else if rest.starts_with("<![CDATA[") {
            if self.is_outside() {
                let message = "A CDATA section is outside the root element.";
                return Err(problem(
                    start..start + 9,
                    message,
                    "Move it into an element.",
                ));
            }
            let Some(text) = self.until(9, "]]>") else {
                let message = "The CDATA section has no end.";
                return Err(problem(start..start + 9, message, "Add ]]> at its end."));
            };
            check_characters(text, start + 9)?;
            self.add(start, XmlKind::CData(text));
            Ok(())
        } else if rest.starts_with("<!DOCTYPE") {
            self.doctype(start)
        } else if rest.starts_with("<?") {
            self.instruction(start)
        } else if rest.starts_with("</") {
            self.close(start)
        } else if rest.starts_with('<') {
            self.element(start)
        } else {
            self.text(start)
        }
    }

    fn text(&mut self, start: usize) -> Result<(), Problem> {
        let length = self.rest().find('<').unwrap_or(self.rest().len());
        let text = &self.rest()[..length];
        if self.is_outside() {
            if let Some(place) = text.find(|c: char| !c.is_ascii_whitespace()) {
                let place = start + place;
                return Err(problem(
                    place..place + char_length(&self.source[place..]),
                    "A text is outside the root element.",
                    "XML has one element around all of its content.",
                ));
            }
            self.position += length;
            return Ok(());
        }
        if let Some(place) = text.find("]]>") {
            return Err(problem(
                start + place..start + place + 3,
                "The signs ]]> are not permitted in a text.",
                "Write ]]&gt; instead.",
            ));
        }
        self.check_text(text, start)?;
        self.position += length;
        self.add(start, XmlKind::Text(text));
        Ok(())
    }

    /// Checks the characters and the entities of a text or of an attribute.
    fn check_text(&self, text: &str, start: usize) -> Result<(), Problem> {
        check_characters(text, start)?;
        for (index, _) in text.match_indices('&') {
            let rest = &text[index + 1..];
            let is_name = |c: char| is_name_part(c) || c == '#';
            let length = rest.find(|c| !is_name(c)).unwrap_or(rest.len());
            let name = &rest[..length];
            let place = start + index..start + index + 1 + length;
            if name.is_empty() || !rest[length..].starts_with(';') {
                return Err(problem(
                    start + index..start + index + 1,
                    "The sign & needs an escape.",
                    "Write &amp; instead.",
                ));
            }
            let is_declared = self.has_external_type || self.entities.contains(name);
            if resolve(name).is_some() || !name.starts_with('#') && is_declared {
                continue;
            }
            let hint = if name == "nbsp" {
                "Write &#160; instead."
            } else {
                "Write the character, or its number such as &#8364;."
            };
            let message = format!("XML does not know the entity &{name};.");
            return Err(problem(place, message, hint));
        }
        Ok(())
    }

    fn comment(&mut self, start: usize) -> Result<(), Problem> {
        let Some(text) = self.until(4, "--") else {
            let message = "The comment has no end.";
            return Err(problem(start..start + 4, message, "Add --> at its end."));
        };
        if !self.rest().starts_with('>') {
            return Err(problem(
                self.position - 2..self.position,
                "A comment of XML cannot contain two hyphens.",
                "Remove one hyphen.",
            ));
        }
        self.position += 1;
        check_characters(text, start + 4)?;
        self.add(start, XmlKind::Comment(text));
        Ok(())
    }

    fn instruction(&mut self, start: usize) -> Result<(), Problem> {
        let Some(text) = self.until(2, "?>") else {
            let message = "The processing instruction has no end.";
            return Err(problem(start..start + 2, message, "Add ?> at its end."));
        };
        check_characters(text, start + 2)?;
        let length = text.find(|c: char| !is_name_part(c)).unwrap_or(text.len());
        let (target, content) = text.split_at(length);
        if !target.starts_with(is_name_start) {
            let message = "The processing instruction has no name.";
            return Err(problem(start..start + 2, message, "Write a name after <?."));
        }
        if target == "xml" && self.nodes.len() > 1 {
            return Err(problem(
                start..self.position,
                "The XML declaration is not at the start.",
                "Move the declaration to the first line, or remove it.",
            ));
        }
        self.add(start, XmlKind::Instruction(target, content.trim()));
        Ok(())
    }

    fn doctype(&mut self, start: usize) -> Result<(), Problem> {
        let place = start..start + "<!DOCTYPE".len();
        if self.has_root || !self.is_outside() {
            let message = "The document type is after the start of the root element.";
            return Err(problem(place, message, "Move it before the first element."));
        }
        // A bracket or a greater-than sign in quotes or in a comment is a text.
        let rest = self.rest();
        let bytes = rest.as_bytes();
        let mut depth = 0_usize;
        let mut index = place.len();
        while let Some(byte) = bytes.get(index) {
            let skip = match byte {
                b'"' | b'\'' => {
                    let quote = &rest[index..=index];
                    rest[index + 1..].find(quote).map(|length| length + 1)
                }
                b'<' if rest[index..].starts_with("<!--") => {
                    rest[index..].find("-->").map(|length| length + 2)
                }
                b'[' => {
                    depth += 1;
                    Some(0)
                }
                b']' => {
                    depth = depth.saturating_sub(1);
                    Some(0)
                }
                b'>' if depth == 0 => break,
                _ => Some(0),
            };
            let Some(skip) = skip else {
                index = bytes.len();
                break;
            };
            index += skip + 1;
        }
        if index >= bytes.len() {
            let message = "The document type has no end.";
            return Err(problem(place, message, "Add > at its end."));
        }
        self.position += index + 1;
        self.declare_entities(&rest[..index]);
        self.add(start, XmlKind::Doctype);
        Ok(())
    }

    fn declare_entities(&mut self, doctype: &'a str) {
        let (head, subset) = doctype.split_once('[').unwrap_or((doctype, ""));
        self.has_external_type =
            head.contains("SYSTEM") || head.contains("PUBLIC") || subset.contains("<!ENTITY %");
        for declaration in subset.split("<!ENTITY").skip(1) {
            let name = declaration.trim_start();
            let length = name.find(|c| !is_name_part(c)).unwrap_or(name.len());
            self.entities.insert(&name[..length]);
        }
    }

    fn name(&mut self) -> Option<&'a str> {
        let rest = self.rest();
        let length = rest.find(|c| !is_name_part(c)).unwrap_or(rest.len());
        let name = rest[..length]
            .starts_with(is_name_start)
            .then_some(&rest[..length])?;
        self.position += length;
        Some(name)
    }

    /// Skips the space, and returns whether it exists.
    fn skip_space(&mut self) -> bool {
        let rest = self.rest();
        let length = rest.len() - rest.trim_start_matches([' ', '\t', '\r', '\n']).len();
        self.position += length;
        length > 0
    }

    fn element(&mut self, start: usize) -> Result<(), Problem> {
        self.position += 1;
        let Some(name) = self.name() else {
            return Err(problem(
                start..start + 1,
                "The sign < does not start an element.",
                "Write &lt; for the sign itself.",
            ));
        };
        if self.is_outside() {
            if self.has_root {
                return Err(problem(
                    start..self.position,
                    "The content has a second root element.",
                    "XML has one element around all of its content.",
                ));
            }
            self.has_root = true;
        }
        let place = start..self.position;
        let mut attributes: Vec<Attribute> = Vec::new();
        let is_empty_tag = loop {
            let has_space = self.skip_space();
            if self.rest().starts_with("/>") {
                self.position += 2;
                break true;
            }
            if self.rest().starts_with('>') {
                self.position += 1;
                break false;
            }
            if self.rest().is_empty() || self.rest().starts_with('<') {
                let message = format!("The tag of {name} has no end.");
                return Err(problem(place, message, "Add > at the end of the tag."));
            }
            if !has_space {
                return Err(problem(
                    self.here(),
                    "A space is missing before this character.",
                    "Separate the attributes with spaces.",
                ));
            }
            let attribute = self.attribute()?;
            if attributes.iter().any(|known| known.name == attribute.name) {
                let message = format!("The attribute {} occurs twice.", attribute.name);
                return Err(problem(attribute.span, message, "Remove one of them."));
            }
            attributes.push(attribute);
        };
        let id = self.add(
            start,
            XmlKind::Element(Element {
                name,
                attributes,
                is_empty_tag,
            }),
        );
        if !is_empty_tag {
            self.open.push(id);
            if self.open.len() > MAX_DEPTH + 1 {
                let message = format!("The content has more than {MAX_DEPTH} levels.");
                return Err(problem(place, message, "Use a part of the content."));
            }
        }
        Ok(())
    }

    /// Returns the bytes of the character at the position.
    fn here(&self) -> Range<usize> {
        self.position..self.position + char_length(self.rest())
    }

    fn attribute(&mut self) -> Result<Attribute<'a>, Problem> {
        let start = self.position;
        let Some(name) = self.name() else {
            return Err(problem(
                self.here(),
                "An attribute cannot start with this character.",
                "Write a name, an equals sign, and a value in quotes.",
            ));
        };
        let place = start..self.position;
        self.skip_space();
        if !self.rest().starts_with('=') {
            let message = format!("The attribute {name} has no value.");
            let hint = "Write an equals sign and a value in quotes.";
            return Err(problem(place, message, hint));
        }
        self.position += 1;
        self.skip_space();
        let quote = match self.rest().chars().next() {
            Some('"') => "\"",
            Some('\'') => "'",
            _ => {
                let message = format!("The value of the attribute {name} has no quotes.");
                return Err(problem(place, message, "Put the value into quotes."));
            }
        };
        let value_start = self.position + 1;
        let Some(value) = self.until(1, quote) else {
            let message = format!("The value of the attribute {name} has no end.");
            return Err(problem(place, message, "Add the closing quote."));
        };
        if let Some(index) = value.find('<') {
            return Err(problem(
                value_start + index..value_start + index + 1,
                "An attribute cannot contain the sign <.",
                "Write &lt; instead, or add the missing quote before it.",
            ));
        }
        self.check_text(value, value_start)?;
        Ok(Attribute {
            name,
            value,
            span: start..self.position,
        })
    }

    fn close(&mut self, start: usize) -> Result<(), Problem> {
        self.position += 2;
        let name = self.name().unwrap_or_default();
        self.skip_space();
        let place = start..self.position;
        if !self.rest().starts_with('>') {
            let message = format!("The end tag of {name} has no end.");
            return Err(problem(place, message, "Add > at the end of the tag."));
        }
        self.position += 1;
        let place = start..self.position;
        let id = self.open.last().copied().unwrap_or_default();
        let open = match &self.nodes[id].kind {
            XmlKind::Element(element) => element.name,
            _ => {
                let message = format!("The end tag of {name} has no start tag.");
                return Err(problem(
                    place,
                    message,
                    "Remove the tag, or add its start tag.",
                ));
            }
        };
        if open != name {
            let message = format!("The end tag of {name} is inside the element {open}.");
            let hint = format!("Close {open} first.");
            return Err(problem(place, message, &hint));
        }
        self.open.pop();
        let end = self.nodes.len();
        let node = &mut self.nodes[id];
        node.end = end;
        node.span.end = self.position;
        Ok(())
    }

    fn finish(mut self) -> Result<Tree<'a>, Problem> {
        let id = self.open.last().copied().unwrap_or_default();
        if let XmlKind::Element(element) = &self.nodes[id].kind {
            let start = self.nodes[id].span.start;
            let name = element.name;
            return Err(problem(
                start..start + 1 + name.len(),
                format!("The element {name} has no end tag."),
                &format!("Add </{name}>."),
            ));
        }
        if !self.has_root {
            let place = self.source.len()..self.source.len();
            let message = "The content has no element.";
            return Err(problem(place, message, "XML needs at least one element."));
        }
        self.nodes[0].end = self.nodes.len();
        Ok(Tree {
            source: self.source,
            nodes: self.nodes,
        })
    }
}

fn check_characters(text: &str, start: usize) -> Result<(), Problem> {
    let Some((index, character)) = text.char_indices().find(|(_, c)| !is_character(*c)) else {
        return Ok(());
    };
    let place = start + index..start + index + character.len_utf8();
    let message = format!(
        "XML does not permit the character U+{:04X}.",
        u32::from(character)
    );
    Err(problem(place, message, "Remove the character."))
}

fn char_length(text: &str) -> usize {
    text.chars().next().map_or(0, char::len_utf8)
}

fn problem(place: Range<usize>, message: impl Into<String>, hint: &str) -> Problem {
    Problem::new(message).hint(hint).at(place)
}
