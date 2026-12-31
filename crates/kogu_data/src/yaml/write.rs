//! Writes a YAML tree with its comments.

use super::{
    scalar,
    tree::{Comment, Content, Document, Item, Notation, Stream},
};
use crate::output::{Output, Style};

/// The spaces of a level if the style has no spaces. YAML does not permit tabs.
const DEFAULT_WIDTH: usize = 2;
/// The width of a dash and its space.
const DASH: usize = 2;
/// The number of bytes of a list or a map that stays in brackets. A longer one gets a line
/// for each entry.
const MAX_FLOW: usize = 80;
/// The number of bytes of a key without a question mark. The specification permits 1,024
/// characters with all escapes.
const MAX_SIMPLE_KEY: usize = 500;

/// Writes all documents. The compact style has one line for each document, and no comments.
pub fn write(stream: &Stream, style: Style, source: &str) -> Output {
    let mut output = Output::default();
    let mut writer = Writer {
        width: match style {
            Style::Spaces(width) => width,
            Style::Tab | Style::Compact => DEFAULT_WIDTH,
        },
        source,
        output: &mut output,
    };
    for (index, document) in stream.documents.iter().enumerate() {
        if style == Style::Compact {
            writer.directives(document, index > 0);
            if index > 0 || !document.directives.is_empty() {
                writer.output.push("---\n");
            }
            let text = writer.flow(&document.root);
            writer.output.push(&text);
            writer.output.push("\n");
        } else {
            writer.document(document, index > 0);
        }
    }
    output
}

struct Writer<'a> {
    width: usize,
    source: &'a str,
    output: &'a mut Output,
}

impl Writer<'_> {
    /// Writes the lines with a percent sign. The document before them needs an end.
    fn directives(&mut self, document: &Document, has_previous: bool) {
        if has_previous && !document.directives.is_empty() {
            self.output.push("...\n");
        }
        for directive in &document.directives {
            self.output.push(directive);
            self.output.push("\n");
        }
    }

    fn document(&mut self, document: &Document, has_previous: bool) {
        self.comments(&document.head, 0);
        self.directives(document, has_previous);
        let root = &document.root;
        let is_block = is_block(root);
        let has_marker = has_previous || document.is_explicit;
        if has_marker {
            self.output.push("---");
        }
        if is_block {
            self.introduction(root, has_marker);
            if has_marker || root.anchor.is_some() || root.tag.is_some() || root.head.is_some() {
                self.output.push("\n");
            }
            self.comments(&root.before, 0);
            self.block(root, 0, false);
        } else if is_missing(root) && root.head.is_none() && root.before.is_empty() {
            self.output.push("\n");
        } else {
            self.value(root, &root.before, 0, has_marker);
        }
        self.comments(&document.tail, 0);
    }

    fn indent(&mut self, column: usize) {
        self.output.push(&" ".repeat(column));
    }

    fn comments(&mut self, comments: &[Comment], column: usize) {
        for comment in comments {
            if comment.has_gap {
                self.gap();
            }
            self.indent(column);
            self.output.push(&comment.text);
            self.output.push("\n");
        }
    }

    /// Adds an empty line between two entries.
    fn gap(&mut self) {
        let text = &self.output.text;
        if !text.is_empty() && !text.ends_with("\n\n") {
            self.output.push("\n");
        }
    }

    /// Writes the anchor, the tag, and the comment after a key or a dash.
    fn introduction(&mut self, item: &Item, has_space: bool) {
        let properties = properties(item);
        if !properties.is_empty() {
            self.output.push(if has_space { " " } else { "" });
            self.output.push(properties.trim_end());
        }
        if let Some(head) = &item.head {
            let has_space = has_space || !properties.is_empty();
            self.output.push(if has_space { " " } else { "" });
            self.output.push(head);
        }
    }

    /// Writes a value after a key or a dash, and the end of its last line. The entries of
    /// the parent start at `column`.
    fn value(&mut self, item: &Item, before: &[Comment], column: usize, has_space: bool) {
        if self.output.is_full {
            return;
        }
        let inner = column + self.width;
        if is_block(item) {
            self.introduction(item, has_space);
            self.output.push("\n");
            self.comments(before, inner);
            self.block(item, inner, false);
            return;
        }
        let mut comments: Vec<_> = item.head.iter().chain(&item.after).cloned().collect();
        self.output.push(if has_space { " " } else { "" });
        if !before.is_empty() {
            if let Some(head) = &item.head {
                self.output.push(head);
                comments.remove(0);
            }
            self.trim_line();
            self.output.push("\n");
            self.comments(before, inner);
            self.indent(inner);
        }
        self.output.push(&properties(item));
        let comment = comments.join(" ");
        if !self.lines(item, column, &comment) {
            let text = self.content(item, false);
            self.output.push(&text);
            // A missing value leaves only the space before its comment.
            if !comment.is_empty() {
                self.output.push(if text.is_empty() { "" } else { " " });
                self.output.push(&comment);
            }
            if comment.is_empty() && text.is_empty() {
                self.trim_line();
            }
            self.output.push("\n");
        }
    }

    /// Removes the spaces at the end of the last line.
    fn trim_line(&mut self) {
        let length = self.output.text.trim_end_matches(' ').len();
        self.output.text.truncate(length);
    }

    /// Writes a text with several lines as a block. Returns whether the text has the form.
    fn lines(&mut self, item: &Item, column: usize, comment: &str) -> bool {
        let Content::Scalar { value, style } = &item.content else {
            return false;
        };
        let (sign, body) = match style {
            Notation::Literal => ("|", value.trim_end_matches('\n').to_owned()),
            Notation::Folded => match self.folded_lines(item) {
                // The span of the text starts after its first empty lines.
                Some(body) => {
                    let empty = value.len() - value.trim_start_matches('\n').len();
                    (">", "\n".repeat(empty) + &body)
                }
                None => return false,
            },
            _ => return false,
        };
        let is_printable = |c: char| c == '\n' || c == '\t' || scalar::is_printable(c);
        if value.trim_matches('\n').is_empty() || !value.chars().all(is_printable) {
            return false;
        }
        self.output.push(sign);
        if body.trim_start_matches('\n').starts_with([' ', '\t']) {
            self.output.push(&self.width.to_string());
        }
        self.output
            .push(match value.len() - value.trim_end_matches('\n').len() {
                0 => "-",
                1 => "",
                _ => "+",
            });
        if !comment.is_empty() {
            self.output.push(" ");
            self.output.push(comment);
        }
        self.output.push("\n");
        let ends = value.len() - value.trim_end_matches('\n').len();
        for line in body.split('\n') {
            if !line.is_empty() {
                self.indent(column + self.width);
                self.output.push(line);
            }
            self.output.push("\n");
        }
        self.output.push(&"\n".repeat(ends.saturating_sub(1)));
        true
    }

    /// Returns the lines of a folded text from the source. The breaks of the lines are the
    /// choice of the author, and the value does not contain them.
    fn folded_lines(&self, item: &Item) -> Option<String> {
        let start = self.source.get(..item.span.start)?.rfind('\n')? + 1;
        let lines = self.source.get(start..item.span.end)?;
        let first = lines.lines().find(|line| !line.trim().is_empty())?;
        let indent = first.len() - first.trim_start_matches(' ').len();
        // The start of the span shows the column that the parser removed. A difference means
        // that the header has a number for the indentation.
        let has_number = item.span.start - start != indent
            && self.source.get(item.span.clone())?.starts_with([' ', '\t']);
        if has_number {
            return None;
        }
        let lines: Vec<_> = lines
            .lines()
            .map(|line| line.get(indent..).unwrap_or_default())
            .collect();
        Some(lines.join("\n").trim_end_matches('\n').to_owned())
    }

    /// Writes the entries of a list or of a map. The first line has its spaces already if
    /// `is_inline` is on.
    fn block(&mut self, item: &Item, column: usize, is_inline: bool) {
        let tail = match &item.content {
            Content::List { items, tail, .. } => {
                for (index, item) in items.iter().enumerate() {
                    if self.output.is_full {
                        return;
                    }
                    self.start_entry(item, column, index, is_inline);
                    self.output.push("-");
                    self.element(item, column);
                }
                tail
            }
            Content::Map { entries, tail, .. } => {
                for (index, (key, value)) in entries.iter().enumerate() {
                    if self.output.is_full {
                        return;
                    }
                    self.start_entry(key, column, index, is_inline);
                    self.key(key, column);
                    self.value(value, &value.before, column, true);
                }
                tail
            }
            _ => return,
        };
        self.comments(tail, column);
    }

    /// Writes the lines before an entry, and the spaces of its first line.
    fn start_entry(&mut self, item: &Item, column: usize, index: usize, is_inline: bool) {
        if is_inline && index == 0 {
            return;
        }
        self.comments(&item.before, column);
        if item.has_gap && (index > 0 || !item.before.is_empty()) {
            self.gap();
        }
        self.indent(column);
    }

    /// Writes an element of a list after its dash. The comments before the element are
    /// already before the dash.
    fn element(&mut self, item: &Item, column: usize) {
        if !is_block(item) {
            let width = std::mem::replace(&mut self.width, DASH);
            self.value(item, &[], column, true);
            self.width = width;
            return;
        }
        let is_free = match &item.content {
            Content::List { items, .. } => items.first().is_some_and(|item| item.before.is_empty()),
            Content::Map { entries, .. } => entries
                .first()
                .is_some_and(|(key, _)| key.before.is_empty()),
            _ => false,
        };
        let is_inline =
            is_free && item.head.is_none() && item.anchor.is_none() && item.tag.is_none();
        if is_inline {
            self.output.push(" ");
        } else {
            self.introduction(item, true);
            self.output.push("\n");
        }
        self.block(item, column + DASH, is_inline);
    }

    fn key(&mut self, key: &Item, column: usize) {
        let is_simple = match &key.content {
            Content::Scalar { value, .. } => value.len() <= MAX_SIMPLE_KEY && !value.contains('\n'),
            Content::Alias(_) => true,
            Content::List { .. } | Content::Map { .. } => false,
        };
        let text = self.flow_entry(key);
        if is_simple {
            self.output.push(&text);
            // A colon can be a part of the name of an alias.
            let is_alias = matches!(key.content, Content::Alias(_));
            self.output.push(if is_alias { " :" } else { ":" });
        } else {
            self.output.push("? ");
            self.output.push(&text);
            self.trim_line();
            self.output.push("\n");
            self.indent(column);
            self.output.push(":");
        }
    }

    /// Returns a value in one line without comments.
    fn flow(&self, item: &Item) -> String {
        properties(item) + &self.content(item, true)
    }

    /// Returns a key or an element in one line. A missing one needs a sign.
    fn flow_entry(&self, item: &Item) -> String {
        if is_missing(item) {
            "~".to_owned()
        } else {
            self.flow(item)
        }
    }

    fn content(&self, item: &Item, is_in_flow: bool) -> String {
        match &item.content {
            Content::Alias(anchor) => format!("*{}", anchor.name),
            Content::Scalar { value, style } => self.scalar(item, value, *style, is_in_flow),
            Content::List { items, .. } => {
                let items: Vec<_> = items.iter().map(|item| self.flow_entry(item)).collect();
                format!("[{}]", items.join(", "))
            }
            Content::Map { entries, .. } => {
                let entries: Vec<_> = entries
                    .iter()
                    .map(|(key, value)| {
                        let is_alias = matches!(key.content, Content::Alias(_));
                        let colon = if is_alias { " :" } else { ":" };
                        let key = self.flow_entry(key);
                        // Not all readers accept a colon directly before a comma.
                        if is_missing(value) {
                            return key;
                        }
                        format!("{key}{colon} {}", self.flow(value))
                    })
                    .collect();
                format!("{{{}}}", entries.join(", "))
            }
        }
    }

    fn scalar(&self, item: &Item, value: &str, style: Notation, is_in_flow: bool) -> String {
        match style {
            Notation::Missing => String::new(),
            Notation::Plain if scalar::has_plain_form(value, is_in_flow) => value.to_owned(),
            Notation::Single if value.chars().all(scalar::is_printable) => {
                format!("'{}'", value.replace('\'', "''"))
            }
            Notation::Double => {
                // The source keeps the escapes of the author.
                let literal = self.source.get(item.span.clone()).unwrap_or_default();
                let is_literal = literal.len() > 1
                    && literal.starts_with('"')
                    && literal.ends_with('"')
                    && !literal.contains(['\n', '\r']);
                if is_literal {
                    literal.to_owned()
                } else {
                    scalar::quote(value)
                }
            }
            _ => scalar::quote(value),
        }
    }
}

fn is_missing(item: &Item) -> bool {
    let style = Notation::Missing;
    matches!(&item.content, Content::Scalar { style: found, .. } if *found == style)
        && item.anchor.is_none()
        && item.tag.is_none()
}

/// Returns the anchor and the tag with a space at the end.
fn properties(item: &Item) -> String {
    let anchor = item
        .anchor
        .iter()
        .map(|anchor| format!("&{} ", anchor.name));
    let tag = item.tag.iter().map(|tag| format!("{} ", tag.original()));
    anchor.chain(tag).collect()
}

/// Returns whether each entry of a value has its own line. Short brackets of the source stay
/// if no comment is in them.
fn is_block(item: &Item) -> bool {
    let (is_empty, is_flow, has_tail) = match &item.content {
        Content::List {
            items,
            is_flow,
            tail,
        } => (items.is_empty(), *is_flow, !tail.is_empty()),
        Content::Map {
            entries,
            is_flow,
            tail,
        } => (entries.is_empty(), *is_flow, !tail.is_empty()),
        _ => return false,
    };
    has_tail || !is_empty && (!is_flow || item.span.len() > MAX_FLOW || has_inner_comment(item))
}

fn has_comment(item: &Item) -> bool {
    !item.before.is_empty()
        || item.head.is_some()
        || item.after.is_some()
        || has_inner_comment(item)
}

fn has_inner_comment(item: &Item) -> bool {
    match &item.content {
        Content::List { items, tail, .. } => !tail.is_empty() || items.iter().any(has_comment),
        Content::Map { entries, tail, .. } => {
            let mut entries = entries.iter();
            !tail.is_empty() || entries.any(|(key, value)| has_comment(key) || has_comment(value))
        }
        _ => false,
    }
}
