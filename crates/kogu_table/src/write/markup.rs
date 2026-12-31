//! Writes rows as a table in Markdown or HTML.

use unicode_width::UnicodeWidthStr as _;

use super::Form;
use crate::grid::{Cell, Grid};

/// The most characters that align the columns of a Markdown text. A longer value would
/// make all rows as long.
const LONGEST_ALIGNMENT: usize = 40;
/// The shortest line below the title of a column in Markdown.
const SHORTEST_RULE: usize = 3;

/// A table in GitHub Flavored Markdown.
pub(super) struct Markdown {
    widths: Vec<usize>,
    are_numbers: Vec<bool>,
}

impl Markdown {
    pub fn new(grid: &Grid) -> Self {
        let mut widths: Vec<_> = grid
            .names
            .iter()
            .map(|name| escape(name).width().max(SHORTEST_RULE))
            .collect();
        let mut are_numbers = vec![!grid.rows.is_empty(); widths.len()];
        for row in &grid.rows {
            for (index, cell) in row.iter().enumerate() {
                widths[index] = widths[index].max(escape(cell.as_str()).width());
                are_numbers[index] &= matches!(cell, Cell::Number(_) | Cell::Missing);
            }
        }
        for width in &mut widths {
            *width = (*width).min(LONGEST_ALIGNMENT);
        }
        Self {
            widths,
            are_numbers,
        }
    }

    fn line<'a>(&self, text: &mut String, values: impl Iterator<Item = &'a str>) {
        text.push('|');
        let columns = self.widths.iter().zip(&self.are_numbers);
        for ((width, is_number), value) in columns.zip(values) {
            let value = escape(value);
            let space = " ".repeat(width.saturating_sub(value.width()));
            let (before, after) = if *is_number {
                (space.as_str(), "")
            } else {
                ("", space.as_str())
            };
            for part in [" ", before, &value, after, " |"] {
                text.push_str(part);
            }
        }
        text.push('\n');
    }
}

impl Form for Markdown {
    fn start(&mut self, text: &mut String, grid: &Grid) {
        self.line(text, grid.names.iter().map(String::as_str));
        text.push('|');
        for (width, is_number) in self.widths.iter().zip(&self.are_numbers) {
            let end = if *is_number { ": |" } else { "- |" };
            text.push(' ');
            text.push_str(&"-".repeat(width - 1));
            text.push_str(end);
        }
        text.push('\n');
    }

    fn row(&mut self, text: &mut String, _: usize, row: &[Cell]) {
        self.line(text, row.iter().map(Cell::as_str));
    }

    fn end(&mut self, _: &mut String, _: usize) {}
}

/// Removes the meaning of the characters that Markdown reads in a table.
fn escape(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    for (index, character) in text.char_indices() {
        let after = &text[index + character.len_utf8()..];
        // An underscore between two letters has no meaning.
        let is_inside_word = || {
            text[..index].ends_with(char::is_alphanumeric)
                && after.starts_with(char::is_alphanumeric)
        };
        match character {
            '\r' if after.starts_with('\n') => {}
            '\r' | '\n' => result.push_str("<br>"),
            '\\' | '`' | '*' | '<' | '|' | '[' => result.extend(['\\', character]),
            '_' if !is_inside_word() => result.push_str("\\_"),
            _ => result.push(character),
        }
    }
    result
}

/// A table in HTML.
pub(super) struct Html;

impl Html {
    fn line<'a>(text: &mut String, element: &str, values: impl Iterator<Item = &'a str>) {
        text.push_str("    <tr>\n");
        for value in values {
            text.push_str("      <");
            text.push_str(element);
            text.push('>');
            for character in value.replace("\r\n", "\n").chars() {
                match character {
                    '&' => text.push_str("&amp;"),
                    '<' => text.push_str("&lt;"),
                    '>' => text.push_str("&gt;"),
                    '\r' | '\n' => text.push_str("<br>"),
                    _ => text.push(character),
                }
            }
            text.push_str("</");
            text.push_str(element);
            text.push_str(">\n");
        }
        text.push_str("    </tr>\n");
    }
}

impl Form for Html {
    fn start(&mut self, text: &mut String, grid: &Grid) {
        text.push_str("<table>\n  <thead>\n");
        Self::line(text, "th", grid.names.iter().map(String::as_str));
        text.push_str("  </thead>\n  <tbody>\n");
    }

    fn row(&mut self, text: &mut String, _: usize, row: &[Cell]) {
        Self::line(text, "td", row.iter().map(Cell::as_str));
    }

    fn end(&mut self, text: &mut String, _: usize) {
        text.push_str("  </tbody>\n</table>\n");
    }
}
