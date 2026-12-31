//! Writes TOML from a value of another format.

use crate::{
    output::{Output, Style},
    value::{Kind, Member, Node, NotFinite},
    yaml,
};

/// A longer line with a list gets a line for each element.
pub const MAX_LINE: usize = 80;

/// What TOML cannot contain.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Adapted {
    /// The number of null values that the result does not contain.
    pub nulls: usize,
    /// The number of whole numbers that became a text, because they need more than 64 bits.
    pub long_numbers: usize,
}

/// Removes the null values, and changes long whole numbers to texts.
pub fn adapt(node: &mut Node, adapted: &mut Adapted) {
    let is_null = |node: &Node| node.kind == Kind::Null;
    match &mut node.kind {
        Kind::List(items) => {
            let length = items.len();
            items.retain(|item| !is_null(item));
            adapted.nulls += length - items.len();
            items.iter_mut().for_each(|item| adapt(item, adapted));
        }
        Kind::Map(members) => {
            let length = members.len();
            members.retain(|member| !is_null(&member.value));
            adapted.nulls += length - members.len();
            for member in members {
                adapt(&mut member.value, adapted);
            }
        }
        Kind::Number(number) => {
            let is_whole = !number.contains(['.', 'e', 'E']);
            if is_whole && number.parse::<i64>().is_err() {
                adapted.long_numbers += 1;
                node.kind = Kind::text(std::mem::take(number));
            }
        }
        _ => {}
    }
}

/// Writes the members of a map. The value must come from [`adapt`].
pub fn write(members: &[Member], style: Style) -> Output {
    let mut output = Output::default();
    Writer {
        style,
        output: &mut output,
    }
    .table(members, "");
    output
}

struct Writer<'a> {
    style: Style,
    output: &'a mut Output,
}

impl Writer<'_> {
    /// Writes the simple values first. TOML assigns all lines after a header to its table.
    fn table(&mut self, members: &[Member], path: &str) {
        for member in members.iter().filter(|member| !is_table(&member.value)) {
            if self.output.is_full {
                return;
            }
            let key = key(&member.key);
            let equals = if self.style == Style::Compact {
                "="
            } else {
                " = "
            };
            let text = self.value(&member.value, key.len() + equals.len());
            self.output.push(&key);
            self.output.push(equals);
            self.output.push(&text);
            self.output.push("\n");
        }
        for member in members.iter().filter(|member| is_table(&member.value)) {
            if self.output.is_full {
                return;
            }
            let key = key(&member.key);
            let path = if path.is_empty() {
                key
            } else {
                format!("{path}.{key}")
            };
            match &member.value.kind {
                Kind::Map(members) => {
                    // The headers of the inner tables create the outer one.
                    let has_only_tables =
                        !members.is_empty() && members.iter().all(|member| is_table(&member.value));
                    if !has_only_tables {
                        self.header(&format!("[{path}]"));
                    }
                    self.table(members, &path);
                }
                Kind::List(items) => {
                    for item in items {
                        if let Kind::Map(members) = &item.kind {
                            self.header(&format!("[[{path}]]"));
                            self.table(members, &path);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn header(&mut self, header: &str) {
        if !self.output.text.is_empty() && self.style != Style::Compact {
            self.output.push("\n");
        }
        self.output.push(header);
        self.output.push("\n");
    }

    /// Returns the text of a value after a key with `start` bytes.
    fn value(&self, node: &Node, start: usize) -> String {
        if self.style != Style::Compact {
            if let Kind::Text(text) = &node.kind
                && text.contains('\n')
            {
                return long_text(text);
            }
            if let Kind::List(items) = &node.kind
                && !items.is_empty()
                && start + self.inline(node).len() > MAX_LINE
            {
                return self.lines(items, 0);
            }
        }
        self.inline(node)
    }

    /// Returns a list with a line for each element.
    fn lines(&self, items: &[Node], level: usize) -> String {
        let mut text = "[\n".to_owned();
        for item in items {
            let indent = self.style.indent(level + 1);
            let inline = self.inline(item);
            let item = match &item.kind {
                Kind::List(items) if indent.len() + inline.len() > MAX_LINE => {
                    self.lines(items, level + 1)
                }
                _ => inline,
            };
            text.push_str(&format!("{indent}{item},\n"));
        }
        text + &self.style.indent(level) + "]"
    }

    /// Returns a value in one line.
    fn inline(&self, node: &Node) -> String {
        let is_compact = self.style == Style::Compact;
        let comma = if is_compact { "," } else { ", " };
        match &node.kind {
            // `adapt` removes the null values.
            Kind::Null => "\"\"".to_owned(),
            Kind::Bool(value) => value.to_string(),
            Kind::Number(number) | Kind::Date(number) => number.clone(),
            Kind::NotFinite(number) => match number {
                NotFinite::Infinity => "inf",
                NotFinite::NegativeInfinity => "-inf",
                NotFinite::Nan => "nan",
            }
            .to_owned(),
            Kind::Text(text) => yaml::quote(text),
            Kind::List(items) => {
                let items: Vec<_> = items.iter().map(|item| self.inline(item)).collect();
                format!("[{}]", items.join(comma))
            }
            Kind::Map(members) if members.is_empty() => "{}".to_owned(),
            Kind::Map(members) => {
                let equals = if is_compact { "=" } else { " = " };
                let members: Vec<_> = members
                    .iter()
                    .map(|member| key(&member.key) + equals + &self.inline(&member.value))
                    .collect();
                let members = members.join(comma);
                if is_compact {
                    format!("{{{members}}}")
                } else {
                    format!("{{ {members} }}")
                }
            }
        }
    }
}

/// Returns whether a value has its own header.
fn is_table(node: &Node) -> bool {
    match &node.kind {
        Kind::Map(_) => true,
        Kind::List(items) => {
            !items.is_empty() && items.iter().all(|item| matches!(item.kind, Kind::Map(_)))
        }
        _ => false,
    }
}

fn key(key: &str) -> String {
    let is_bare = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-');
    if !key.is_empty() && key.chars().all(is_bare) {
        key.to_owned()
    } else {
        yaml::quote(key)
    }
}

/// Returns a text with its line breaks between three double quotes.
fn long_text(text: &str) -> String {
    let lines: Vec<_> = text
        .split('\n')
        .map(|line| {
            let quoted = yaml::quote(line);
            quoted[1..quoted.len() - 1].to_owned()
        })
        .collect();
    format!("\"\"\"\n{}\"\"\"", lines.join("\n"))
}
