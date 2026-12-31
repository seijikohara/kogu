//! Reads texts whose lines a character divides into values, such as CSV.

use std::collections::BTreeMap;

/// The part of the text that decides about the separator, in bytes.
const HEAD: usize = 65_536;
/// The number of rows that decide about the separator.
const HEAD_ROWS: usize = 200;
/// The steps between no row and all rows with the usual number of values. Two separators
/// in the same step are equally regular, although one row can be wrong.
const REGULARITY_STEPS: usize = 10;

/// The separators in the order of the preference. A comma is often inside a value.
const SEPARATORS: [u8; 4] = *b"\t;|,";

/// A row with its position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Record {
    /// The number of its first line. It starts at 1.
    pub line: usize,
    pub values: Vec<String>,
}

/// Reads the rows of a text one after the other.
pub(crate) struct Reader<'a> {
    text: &'a str,
    separator: u8,
    position: usize,
    line: usize,
    pub blank_lines: usize,
    pub open_quote: Option<(usize, usize)>,
}

impl<'a> Reader<'a> {
    /// Creates a reader. The separator is an ASCII character.
    pub fn new(text: &'a str, separator: u8) -> Self {
        Self {
            text,
            separator,
            position: 0,
            line: 1,
            blank_lines: 0,
            open_quote: None,
        }
    }

    /// Moves over the first line if it names the separator for Excel, such as `sep=;`.
    pub fn skip_directive(&mut self) {
        if let Some((_, length)) = directive(self.text) {
            self.position = length;
            self.line = 2;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.position).copied()
    }

    /// Moves over a line break.
    fn skip_break(&mut self) -> bool {
        let length = match self.peek() {
            Some(b'\n') => 1,
            Some(b'\r') if self.text.as_bytes().get(self.position + 1) == Some(&b'\n') => 2,
            Some(b'\r') => 1,
            _ => return false,
        };
        self.position += length;
        self.line += 1;
        true
    }

    /// Adds the text up to the next separator or line break to the value.
    fn read_plain(&mut self, value: &mut String) {
        let rest = &self.text[self.position..];
        let is_end = |byte: u8| byte == self.separator || byte == b'\n' || byte == b'\r';
        // An ASCII byte is never a part of a longer character.
        let length = rest.bytes().position(is_end).unwrap_or(rest.len());
        value.push_str(&rest[..length]);
        self.position += length;
    }

    /// Adds the text between two quotation marks to the value.
    fn read_quoted(&mut self, value: &mut String) {
        let (start, line) = (self.position, self.line);
        self.position += 1;
        loop {
            let rest = &self.text[self.position..];
            let Some(length) = rest.find('"') else {
                self.open_quote = Some((start, line));
                value.push_str(rest);
                self.position = self.text.len();
                return;
            };
            let part = &rest[..length];
            let returns = part.matches('\r').count() - part.matches("\r\n").count();
            self.line += part.matches('\n').count() + returns;
            value.push_str(part);
            self.position += length + 1;
            if self.peek() != Some(b'"') {
                return;
            }
            value.push('"');
            self.position += 1;
        }
    }
}

impl Iterator for Reader<'_> {
    type Item = Record;

    fn next(&mut self) -> Option<Record> {
        while self.skip_break() {
            self.blank_lines += 1;
        }
        self.peek()?;
        let mut record = Record {
            line: self.line,
            values: Vec::new(),
        };
        loop {
            let mut value = String::new();
            if self.peek() == Some(b'"') {
                self.read_quoted(&mut value);
            }
            self.read_plain(&mut value);
            record.values.push(value);
            if self.peek() != Some(self.separator) {
                self.skip_break();
                return Some(record);
            }
            self.position += 1;
        }
    }
}

/// Returns the separator that gives each row the same number of values, or `None` if no
/// separator divides the rows. A separator that fits the first row comes first, because
/// a decimal comma divides only the other rows.
pub(crate) fn detect(text: &str) -> Option<u8> {
    if let Some((separator, _)) = directive(text) {
        return Some(separator);
    }
    let regularity = |separator| {
        let shape = shape(text, separator);
        let steps = (shape.regular * REGULARITY_STEPS + shape.rows / 2) / shape.rows.max(1);
        let fits_header = shape.first == shape.columns && shape.regular * 2 > shape.rows;
        (shape.columns > 1).then_some((fits_header, steps, shape.columns))
    };
    let mut best = None;
    for separator in SEPARATORS {
        let score = regularity(separator);
        if score > best.map(|(_, score)| score) {
            best = score.map(|score| (separator, score));
        }
    }
    best.map(|(separator, _)| separator)
}

/// How regular the start of a text is.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Shape {
    /// The rows in the start of the text.
    pub rows: usize,
    /// The usual number of values in a row.
    pub columns: usize,
    /// The number of values in the first row.
    pub first: usize,
    /// The rows with the usual number of values.
    pub regular: usize,
    /// Whether the start is the complete text.
    pub is_complete: bool,
    /// Whether a quotation mark in the start has no end.
    pub is_open: bool,
    /// Whether the separator is only at the end of each row, as in many programs.
    pub is_ending: bool,
}

/// Counts the values in the first rows of a text.
pub(crate) fn shape(text: &str, separator: u8) -> Shape {
    let mut head = text;
    if text.len() > HEAD {
        head = &text[..text.floor_char_boundary(HEAD)];
        // The last line is not complete.
        head = &head[..head.rfind(['\n', '\r']).map_or(head.len(), |end| end + 1)];
    }
    let mut reader = Reader::new(head, separator);
    reader.skip_directive();
    let mut counts = BTreeMap::new();
    let (mut rows, mut first) = (0, 0);
    let mut is_ending = true;
    for record in reader.by_ref().take(HEAD_ROWS) {
        if rows == 0 {
            first = record.values.len();
        }
        rows += 1;
        is_ending &= matches!(&record.values[..], [_, last] if last.is_empty());
        *counts.entry(record.values.len()).or_insert(0) += 1;
    }
    let usual = counts.into_iter().max_by_key(|(_, rows)| *rows);
    let (columns, regular) = usual.unwrap_or_default();
    Shape {
        rows,
        columns,
        first,
        regular,
        is_complete: reader.position == text.len(),
        is_open: reader.open_quote.is_some(),
        is_ending: is_ending && rows > 0,
    }
}

/// Reports whether the second line is the line below the header of a table in Markdown,
/// such as `|---|:-:|`.
pub(crate) fn is_markdown(text: &str) -> bool {
    let line = text.lines().nth(1).unwrap_or_default();
    let is_rule = |c: char| matches!(c, '-' | ':' | '|') || c.is_whitespace();
    line.contains('|') && line.contains('-') && line.chars().all(is_rule)
}

/// Reads the line `sep=;` that Excel accepts at the start of a file. The function
/// returns the separator and the length of the line.
fn directive(text: &str) -> Option<(u8, usize)> {
    let rest = text.strip_prefix("sep=")?;
    let separator = *rest.as_bytes().first().filter(|byte| byte.is_ascii())?;
    let after = &rest[1..];
    let length = ["\r\n", "\n", "\r"]
        .iter()
        .find(|line_break| after.starts_with(**line_break))?
        .len();
    let is_usable = !matches!(separator, b'"' | b'\n' | b'\r');
    is_usable.then_some((separator, "sep=".len() + 1 + length))
}

/// Returns the name of a separator for the window.
pub(crate) fn name(separator: u8) -> String {
    match separator {
        b',' => "Comma".to_owned(),
        b'\t' => "Tab".to_owned(),
        b';' => "Semicolon".to_owned(),
        b'|' => "Pipe".to_owned(),
        _ => char::from(separator).to_string(),
    }
}

#[cfg(test)]
#[path = "delimited_tests.rs"]
mod tests;
