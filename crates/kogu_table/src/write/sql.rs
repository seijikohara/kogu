//! Writes rows as `INSERT` statements.

use super::Form;
use crate::{
    grid::{Cell, Grid},
    sql::Dialect,
};

/// The most rows in one statement. SQL Server accepts no more rows after `VALUES`.
const STATEMENT_ROWS: usize = 1000;

pub(super) struct Insert {
    head: String,
}

impl Insert {
    /// Creates the form. The name of the table can contain the name of its schema.
    pub fn new(grid: &Grid, table: &str) -> Self {
        let table: Vec<_> = table.split('.').map(identifier).collect();
        let columns: Vec<_> = grid.names.iter().map(|name| identifier(name)).collect();
        let (table, columns) = (table.join("."), columns.join(", "));
        Self {
            head: format!("INSERT INTO {table} ({columns}) VALUES\n"),
        }
    }
}

impl Form for Insert {
    fn start(&mut self, _: &mut String, _: &Grid) {}

    fn row(&mut self, text: &mut String, index: usize, row: &[Cell]) {
        if index.is_multiple_of(STATEMENT_ROWS) {
            if index > 0 {
                text.push_str(";\n\n");
            }
            text.push_str(&self.head);
        } else {
            text.push_str(",\n");
        }
        text.push_str("  (");
        for (index, cell) in row.iter().enumerate() {
            if index > 0 {
                text.push_str(", ");
            }
            match cell {
                Cell::Missing => text.push_str("NULL"),
                Cell::Number(number) => text.push_str(number),
                Cell::Boolean(true) => text.push_str("TRUE"),
                Cell::Boolean(false) => text.push_str("FALSE"),
                Cell::Text(value) | Cell::Json(value) => {
                    text.push('\'');
                    text.push_str(&value.replace('\'', "''"));
                    text.push('\'');
                }
            }
        }
        text.push(')');
    }

    fn end(&mut self, text: &mut String, rows: usize) {
        if rows > 0 {
            text.push_str(";\n");
        }
    }
}

/// Returns a name with quotation marks if a server needs them. A name that already has
/// quotation marks stays the same.
fn identifier(name: &str) -> String {
    let is_letter = |c: char| c.is_ascii_alphabetic() || c == '_';
    let is_plain = name.starts_with(is_letter)
        && name.chars().all(|c| is_letter(c) || c.is_ascii_digit())
        && !Dialect::Standard.is_reserved(name);
    let is_quoted = name.len() > 2
        && [('"', '"'), ('`', '`'), ('[', ']')]
            .iter()
            .any(|(open, close)| {
                let inner = name.strip_prefix(*open);
                let inner = inner.and_then(|name| name.strip_suffix(*close));
                inner.is_some_and(|inner| !inner.contains(*close))
            });
    if is_plain || is_quoted {
        name.to_owned()
    } else {
        format!("\"{}\"", name.replace('"', "\"\""))
    }
}
