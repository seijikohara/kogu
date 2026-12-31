//! Formats TOML with its comments.

use kogu_tool::Problem;
use toml_edit::{Array, Decor, DocumentMut, InlineTable, Item, RawString, Table, Value};

use super::write::MAX_LINE;
use crate::output::{Output, Style};

/// Formats a TOML text. The numbers, the texts, and the comments keep their notation. The
/// compact style removes the comments.
///
/// # Errors
///
/// Returns a problem with the place of the first error.
pub fn format(source: &str, style: Style, sorts_keys: bool) -> Result<Output, Problem> {
    let mut document: DocumentMut = source
        .parse()
        .map_err(|error| super::problem(&error, source))?;
    let mut output = Output::default();
    if sorts_keys {
        // The comments at the start of a file belong to the file, and not to the first key.
        let (head, rest) = source.split_at(head_length(source));
        if let Ok(rest) = rest.parse() {
            document = rest;
            if !head.is_empty() && style != Style::Compact {
                output.push(head.trim());
                output.push("\n\n");
            }
        }
        sort(document.as_table_mut(), &mut 0);
    }
    let formatter = Formatter { style };
    let trailing = formatter.comments(text(Some(document.trailing())));
    document.set_trailing(trailing);
    formatter.table(document.as_table_mut());
    output.push(document.to_string().trim_start_matches('\n'));
    Ok(output)
}

/// Returns whether a valid TOML text has a comment.
pub fn has_comments(source: &str) -> bool {
    // The compact style removes only the comments, so a number sign in a text stays.
    let signs = |style| {
        let output = format(source, style, false).unwrap_or_default();
        output.text.matches('#').count()
    };
    source.contains('#') && signs(Style::TWO) != signs(Style::Compact)
}

/// Returns the length of the comments at the start that an empty line separates from the
/// first entry.
fn head_length(source: &str) -> usize {
    let mut position = 0;
    let mut head = 0;
    let mut has_comment = false;
    for line in source.split_inclusive('\n') {
        position += line.len();
        let line = line.trim_start_matches('\u{feff}').trim();
        if line.starts_with('#') {
            has_comment = true;
        } else if !line.is_empty() {
            break;
        } else if has_comment {
            head = position;
        }
    }
    head
}

/// Sorts the keys of all tables. The position decides the order of the headers.
fn sort(table: &mut Table, position: &mut isize) {
    table.sort_values();
    for (_, item) in table.iter_mut() {
        match item {
            Item::Value(value) => sort_value(value),
            Item::Table(table) => {
                if !table.is_dotted() {
                    *position += 1;
                    table.set_position(Some(*position));
                }
                sort(table, position);
            }
            Item::ArrayOfTables(tables) => {
                for table in tables.iter_mut() {
                    *position += 1;
                    table.set_position(Some(*position));
                    sort(table, position);
                }
            }
            Item::None => {}
        }
    }
}

fn sort_value(value: &mut Value) {
    match value {
        Value::Array(array) => array.iter_mut().for_each(sort_value),
        Value::InlineTable(table) => {
            table.sort_values();
            table.iter_mut().for_each(|(_, value)| sort_value(value));
        }
        _ => {}
    }
}

fn text(raw: Option<&RawString>) -> &str {
    raw.and_then(RawString::as_str).unwrap_or_default()
}

/// Returns the comment on the first line of a space.
fn first_comment(space: &str) -> Option<&str> {
    let line = space.lines().next().unwrap_or_default().trim();
    line.starts_with('#').then_some(line)
}

struct Formatter {
    style: Style,
}

impl Formatter {
    fn is_compact(&self) -> bool {
        self.style == Style::Compact
    }

    /// Returns the lines before an entry. Several empty lines become one.
    fn comments(&self, space: &str) -> String {
        let mut result = String::new();
        if self.is_compact() {
            return result;
        }
        let mut has_gap = false;
        // The last line has the spaces before the entry.
        let last = space.rfind('\n').map_or(0, |end| end + 1);
        let lines = space[..last].lines().chain(first_comment(&space[last..]));
        for line in lines.map(str::trim) {
            if line.is_empty() {
                has_gap = true;
                continue;
            }
            if std::mem::take(&mut has_gap) {
                result.push('\n');
            }
            result.push_str(line);
            result.push('\n');
        }
        if has_gap {
            result.push('\n');
        }
        result
    }

    /// Returns the comment after a value or a header.
    fn end_comment(&self, space: &str) -> String {
        match first_comment(space) {
            Some(comment) if !self.is_compact() => format!(" {comment}"),
            _ => String::new(),
        }
    }

    fn table(&self, table: &mut Table) {
        let space = if self.is_compact() { "" } else { " " };
        for (mut key, item) in table.iter_mut() {
            *key.dotted_decor_mut() = Decor::new("", "");
            match item {
                Item::Value(value) => {
                    let before = self.comments(text(key.leaf_decor().prefix()));
                    *key.leaf_decor_mut() = Decor::new(before, space);
                    let after = self.end_comment(text(value.decor().suffix()));
                    self.value(value, 0, key.get().len() + 3);
                    *value.decor_mut() = Decor::new(space, after);
                }
                Item::Table(table) => {
                    *key.leaf_decor_mut() = Decor::new("", "");
                    self.header(table);
                }
                Item::ArrayOfTables(tables) => {
                    *key.leaf_decor_mut() = Decor::new("", "");
                    tables.iter_mut().for_each(|table| self.header(table));
                }
                Item::None => {}
            }
        }
    }

    fn header(&self, table: &mut Table) {
        let mut before = self.comments(text(table.decor().prefix()));
        if !self.is_compact() && !before.starts_with('\n') {
            before.insert(0, '\n');
        }
        let after = self.end_comment(text(table.decor().suffix()));
        *table.decor_mut() = Decor::new(before, after);
        self.table(table);
    }

    /// Formats the inside of a value. The value starts after `start` bytes of its line.
    fn value(&self, value: &mut Value, level: usize, start: usize) {
        match value {
            Value::Array(array) => self.array(array, level, start),
            Value::InlineTable(table) => self.inline_table(table, level),
            _ => {}
        }
    }

    fn array(&self, array: &mut Array, level: usize, start: usize) {
        let spaces = array
            .iter()
            .flat_map(|value| [value.decor().prefix(), value.decor().suffix()])
            .chain([Some(array.trailing())]);
        let has_lines = spaces.map(text).any(|space| space.contains('\n'));
        for (index, value) in array.iter_mut().enumerate() {
            let decor = value.decor().clone();
            self.value(value, level + 1, self.style.indent(level + 1).len());
            let space = if index > 0 && !self.is_compact() {
                " "
            } else {
                ""
            };
            // The next steps read the old space again if the list gets several lines.
            *value.decor_mut() = Decor::new(space, "");
            let is_long = !self.is_compact() && has_lines;
            if is_long {
                *value.decor_mut() = decor;
            }
        }
        let is_long = !array.is_empty() && start + array.to_string().trim().len() > MAX_LINE;
        if self.is_compact() || array.is_empty() && !has_lines || !has_lines && !is_long {
            array.set_trailing("");
            array.set_trailing_comma(false);
            return;
        }
        let inner = self.style.indent(level + 1);
        // A comment after an element goes behind the comma, into the space of the next one.
        let mut carried = String::new();
        for value in array.iter_mut() {
            let space = carried + text(value.decor().prefix());
            carried = text(value.decor().suffix()).to_owned();
            let before = self.line_space(&space, &inner) + &inner;
            *value.decor_mut() = Decor::new(before, "");
        }
        let space = carried + text(Some(array.trailing()));
        array.set_trailing(self.line_space(&space, &inner) + &self.style.indent(level));
        array.set_trailing_comma(!array.is_empty());
    }

    /// Returns the comments before an element, and the end of the last line.
    fn line_space(&self, space: &str, indent: &str) -> String {
        let mut result = self.end_comment(space);
        for line in space.lines().skip(1).map(str::trim) {
            if line.starts_with('#') {
                result.push_str(&format!("\n{indent}{line}"));
            }
        }
        result + "\n"
    }

    fn inline_table(&self, table: &mut InlineTable, level: usize) {
        let mut has_comment = text(Some(table.trailing())).contains('#');
        for (key, value) in table.iter_mut() {
            has_comment |= text(key.leaf_decor().prefix()).contains('#')
                || text(value.decor().suffix()).contains('#');
        }
        let is_compact = self.is_compact();
        let has_lines = has_comment && !is_compact;
        let space = if is_compact { "" } else { " " };
        let inner = self.style.indent(level + 1);
        let last = table.len().saturating_sub(1);
        let mut carried = String::new();
        for (index, (mut key, value)) in table.iter_mut().enumerate() {
            *key.dotted_decor_mut() = Decor::new("", "");
            let before = if has_lines {
                let space = carried + text(key.leaf_decor().prefix());
                self.line_space(&space, &inner) + &inner
            } else {
                space.to_owned()
            };
            *key.leaf_decor_mut() = Decor::new(before, space);
            carried = text(value.decor().suffix()).to_owned();
            self.value(value, level + 1, inner.len());
            let is_end = index == last && !has_lines;
            *value.decor_mut() = Decor::new(space, if is_end { space } else { "" });
        }
        let trailing = if has_lines {
            let space = carried + text(Some(table.trailing()));
            self.line_space(&space, &inner) + &self.style.indent(level)
        } else {
            String::new()
        };
        table.set_trailing(trailing);
        table.set_trailing_comma(has_lines);
    }
}
