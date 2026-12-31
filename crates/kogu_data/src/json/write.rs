//! Writes JSON.

use crate::{
    output::{Output, Style},
    value::{Kind, Node},
};

/// The highest number of bytes in a preview. A row of a table has no space for more.
pub const MAX_PREVIEW: usize = 200;

/// Writes a value as strict JSON.
pub fn write(node: &Node, style: Style) -> Output {
    write_with(node, style, None)
}

/// Adds a value to a text.
pub fn write_to(output: &mut Output, node: &Node, style: Style) {
    let mut writer = Writer {
        style,
        source: None,
        output,
    };
    writer.value(node, 0);
}

/// Writes a value from a JSON source. The texts and the keys keep their escapes.
pub fn write_source(node: &Node, style: Style, source: &str) -> Output {
    write_with(node, style, Some(source))
}

fn write_with(node: &Node, style: Style, source: Option<&str>) -> Output {
    let mut output = Output::default();
    let mut writer = Writer {
        style,
        source,
        output: &mut output,
    };
    writer.value(node, 0);
    output
}

/// Writes values as the entries of a list.
pub fn write_list(nodes: &[&Node], style: Style) -> Output {
    let mut output = Output::default();
    let mut writer = Writer {
        style,
        source: None,
        output: &mut output,
    };
    writer.list(nodes.iter().copied(), 0);
    output
}

/// Returns the start of a value in one line.
pub fn preview(node: &Node) -> String {
    let mut output = Output::with_limit(MAX_PREVIEW);
    write_to(&mut output, node, Style::Compact);
    if output.is_full {
        output.text.push('\u{2026}');
    }
    output.text
}

/// Returns a text in double quotes.
pub fn quote(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for character in text.chars() {
        match character {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            '\u{8}' => quoted.push_str("\\b"),
            '\u{c}' => quoted.push_str("\\f"),
            c if c < ' ' => quoted.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

struct Writer<'a> {
    style: Style,
    source: Option<&'a str>,
    output: &'a mut Output,
}

impl Writer<'_> {
    fn value(&mut self, node: &Node, level: usize) {
        match &node.kind {
            Kind::Null => self.output.push("null"),
            Kind::Bool(true) => self.output.push("true"),
            Kind::Bool(false) => self.output.push("false"),
            Kind::Number(number) => self.output.push(number),
            Kind::NotFinite(number) => self.output.push(&quote(number.name())),
            Kind::Text(text) | Kind::Date(text) => self.text(text, &node.span),
            Kind::List(items) => self.list(items.iter(), level),
            Kind::Map(members) if members.is_empty() => self.output.push("{}"),
            Kind::Map(members) => {
                self.output.push("{");
                for (index, member) in members.iter().enumerate() {
                    if self.output.is_full {
                        return;
                    }
                    self.start_entry(index, level);
                    self.text(&member.key, &member.key_span);
                    let is_compact = self.style == Style::Compact;
                    self.output.push(if is_compact { ":" } else { ": " });
                    self.value(&member.value, level + 1);
                }
                self.output.line(self.style, level);
                self.output.push("}");
            }
        }
    }

    fn list<'n>(&mut self, items: impl ExactSizeIterator<Item = &'n Node>, level: usize) {
        if items.len() == 0 {
            self.output.push("[]");
            return;
        }
        self.output.push("[");
        for (index, item) in items.enumerate() {
            if self.output.is_full {
                return;
            }
            self.start_entry(index, level);
            self.value(item, level + 1);
        }
        self.output.line(self.style, level);
        self.output.push("]");
    }

    fn start_entry(&mut self, index: usize, level: usize) {
        if index > 0 {
            self.output.push(",");
        }
        self.output.line(self.style, level + 1);
    }

    fn text(&mut self, text: &str, span: &std::ops::Range<usize>) {
        let literal = self.source.and_then(|source| source.get(span.clone()));
        match literal.filter(|literal| literal.starts_with('"')) {
            Some(literal) => self.output.push(literal),
            None => self.output.push(&quote(text)),
        }
    }
}
