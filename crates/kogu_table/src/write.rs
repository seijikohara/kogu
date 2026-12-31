//! Writes rows as CSV, JSON, SQL, and other texts.

mod markup;
mod sql;
mod yaml;

use kogu_tool::{
    Choice, Control, Fact, Field, Language, Note, Problem, Report, Text, Tone, format,
};

use crate::grid::{Cell, Grid};

pub(crate) const CSV: Choice = Choice::new("csv", "CSV");
pub(crate) const TSV: Choice = Choice::new("tsv", "TSV");
pub(crate) const JSON: Choice = Choice::new("json", "JSON");
pub(crate) const JSON_LINES: Choice = Choice::new("json-lines", "JSON Lines");
pub(crate) const YAML: Choice = Choice::new("yaml", "YAML");
pub(crate) const MARKDOWN: Choice = Choice::new("markdown", "Markdown");
pub(crate) const HTML: Choice = Choice::new("html", "HTML");
pub(crate) const SQL: Choice = Choice::new("sql", "SQL");

/// The largest text in the window, in bytes.
pub(crate) const TEXT_LIMIT: usize = 20_000_000;
/// The name of the table in SQL if the field is empty.
const TABLE_NAME: &str = "my_table";
/// The number of rows between two checks for a cancellation.
const CHECK_INTERVAL: usize = 1000;

/// Creates the field for the name of the table in SQL.
pub(crate) fn table_field() -> Field {
    Field::line("table", "SQL table")
        .hint(TABLE_NAME)
        .optional()
}

/// A text with some or all rows.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Written {
    text: String,
    pub rows: usize,
}

/// Adds the text with the rows to the report.
///
/// # Errors
///
/// Returns a problem if the user canceled the tool.
pub(crate) fn add_to(
    mut report: Report,
    grid: &Grid,
    form: &str,
    table: &str,
    control: &Control,
) -> Result<(Report, Fact), Problem> {
    let written = write(grid, form, table, TEXT_LIMIT, control)?;
    if written.rows < grid.rows.len() {
        report.push(Note {
            tone: Tone::Caution,
            text: format!(
                "The {} text contains the first {} of {}, because it can have {} at most.",
                title(form).0,
                format::number(written.rows as u64),
                format::count(grid.rows.len(), "row"),
                format::bytes(TEXT_LIMIT as u64),
            ),
        });
    }
    Ok(add_written(report, grid, form, written))
}

/// Returns the name and the language of a form.
fn title(form: &str) -> (&'static str, Language) {
    match form {
        "csv" => ("CSV", Language::Csv),
        "tsv" => ("TSV", Language::Tsv),
        "json-lines" => ("JSON Lines", Language::JsonLines),
        "yaml" => ("YAML", Language::Yaml),
        "markdown" => ("Markdown", Language::Markdown),
        "html" => ("HTML", Language::Html),
        "sql" => ("SQL", Language::Sql),
        _ => ("JSON", Language::Json),
    }
}

/// Adds a text that is complete to the report.
pub(crate) fn add_written(
    mut report: Report,
    grid: &Grid,
    form: &str,
    written: Written,
) -> (Report, Fact) {
    let (title, language) = title(form);
    if form == "sql" && has_backslash(grid) {
        report.push(Note {
            tone: Tone::Caution,
            text: "Some values contain a backslash. MySQL reads the character as an escape, \
                   unless the mode NO_BACKSLASH_ESCAPES is active."
                .to_owned(),
        });
    }
    let size = Fact::new("Size", format::bytes(written.text.len() as u64)).note(title);
    report.push(Text::new(title, written.text, language, "table"));
    (report, size)
}

fn has_backslash(grid: &Grid) -> bool {
    let mut cells = grid.rows.iter().flatten();
    cells.any(|cell| matches!(cell, Cell::Text(text) | Cell::Json(text) if text.contains('\\')))
}

/// Writes the rows up to the limit in bytes. The text always has a valid end.
fn write(
    grid: &Grid,
    form: &str,
    table: &str,
    limit: usize,
    control: &Control,
) -> Result<Written, Problem> {
    let mut writer = Writer::new(grid, form, table, limit);
    for (index, row) in grid.rows.iter().enumerate() {
        if index % CHECK_INTERVAL == 0 {
            control.check()?;
        }
        if !writer.add(row) {
            break;
        }
    }
    Ok(writer.finish())
}

/// Writes one row after the other, up to a limit in bytes.
pub(crate) struct Writer {
    form: Box<dyn Form>,
    text: String,
    rows: usize,
    limit: usize,
}

impl Writer {
    /// Creates a writer for the columns of the grid. Only the form Markdown reads the rows
    /// of the grid, because their widths align its columns.
    pub fn new(grid: &Grid, form: &str, table: &str, limit: usize) -> Self {
        let mut form = new_form(grid, form, table);
        let mut text = String::new();
        form.start(&mut text, grid);
        Self {
            form,
            text,
            rows: 0,
            limit,
        }
    }

    /// Adds a row. The function returns `false` if the row does not fit.
    pub fn add(&mut self, row: &[Cell]) -> bool {
        let end = self.text.len();
        self.form.row(&mut self.text, self.rows, row);
        let fits = self.text.len() <= self.limit;
        if fits {
            self.rows += 1;
        } else {
            self.text.truncate(end);
        }
        fits
    }

    /// Writes the end of the text.
    pub fn finish(mut self) -> Written {
        self.form.end(&mut self.text, self.rows);
        Written {
            text: self.text,
            rows: self.rows,
        }
    }
}

fn new_form(grid: &Grid, form: &str, table: &str) -> Box<dyn Form> {
    match form {
        "csv" => Box::new(Separated(',')),
        "tsv" => Box::new(Separated('\t')),
        "json-lines" => Box::new(JsonLines::new(grid)),
        "yaml" => Box::new(yaml::Yaml::new(grid)),
        "markdown" => Box::new(markup::Markdown::new(grid)),
        "html" => Box::new(markup::Html),
        "sql" => {
            let table = table.trim();
            let table = if table.is_empty() { TABLE_NAME } else { table };
            Box::new(sql::Insert::new(grid, table))
        }
        _ => Box::new(Json::new(grid)),
    }
}

/// Writes the parts of a text.
trait Form {
    /// Writes the text before the first row.
    fn start(&mut self, text: &mut String, grid: &Grid);

    /// Writes the row with the index, and the text between two rows before it.
    fn row(&mut self, text: &mut String, index: usize, row: &[Cell]);

    /// Writes the text after the last row.
    fn end(&mut self, text: &mut String, rows: usize);
}

/// CSV with the rules of RFC 4180, but with the usual line ending of macOS.
struct Separated(char);

impl Separated {
    fn line<'a>(&self, text: &mut String, values: impl Iterator<Item = &'a str>) {
        let start = text.len();
        for (index, value) in values.enumerate() {
            if index > 0 {
                text.push(self.0);
            }
            if value.contains([self.0, '"', '\n', '\r']) {
                text.push('"');
                text.push_str(&value.replace('"', "\"\""));
                text.push('"');
            } else {
                text.push_str(value);
            }
        }
        // A reader skips a line without a character.
        if text.len() == start {
            text.push_str("\"\"");
        }
        text.push('\n');
    }
}

impl Form for Separated {
    fn start(&mut self, text: &mut String, grid: &Grid) {
        self.line(text, grid.names.iter().map(String::as_str));
    }

    fn row(&mut self, text: &mut String, _: usize, row: &[Cell]) {
        self.line(text, row.iter().map(Cell::as_str));
    }

    fn end(&mut self, _: &mut String, _: usize) {}
}

/// Returns the text as a string in JSON.
fn quote(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

fn json_value(cell: &Cell) -> String {
    match cell {
        Cell::Missing => "null".to_owned(),
        Cell::Text(text) => quote(text),
        _ => cell.as_str().to_owned(),
    }
}

/// An array with one object for each row.
struct Json {
    keys: Vec<String>,
}

impl Json {
    fn new(grid: &Grid) -> Self {
        let keys = grid.names.iter().map(|name| quote(name));
        Self {
            keys: keys.collect(),
        }
    }
}

impl Form for Json {
    fn start(&mut self, text: &mut String, _: &Grid) {
        text.push('[');
    }

    fn row(&mut self, text: &mut String, index: usize, row: &[Cell]) {
        text.push_str(if index > 0 { ",\n  {" } else { "\n  {" });
        for (index, (key, cell)) in self.keys.iter().zip(row).enumerate() {
            text.push_str(if index > 0 { ",\n    " } else { "\n    " });
            text.push_str(key);
            text.push_str(": ");
            text.push_str(&json_value(cell));
        }
        text.push_str("\n  }");
    }

    fn end(&mut self, text: &mut String, rows: usize) {
        text.push_str(if rows > 0 { "\n]\n" } else { "]\n" });
    }
}

/// One object in each line.
struct JsonLines {
    keys: Vec<String>,
}

impl JsonLines {
    fn new(grid: &Grid) -> Self {
        Self {
            keys: Json::new(grid).keys,
        }
    }
}

impl Form for JsonLines {
    fn start(&mut self, _: &mut String, _: &Grid) {}

    fn row(&mut self, text: &mut String, _: usize, row: &[Cell]) {
        text.push('{');
        for (index, (key, cell)) in self.keys.iter().zip(row).enumerate() {
            if index > 0 {
                text.push(',');
            }
            text.push_str(key);
            text.push(':');
            text.push_str(&json_value(cell));
        }
        text.push_str("}\n");
    }

    fn end(&mut self, _: &mut String, _: usize) {}
}

#[cfg(test)]
mod tests;
