//! Reads CSV, TSV, and JSON as a table, and converts the rows.

mod columns;
mod decode;
mod delimited;
mod json;

use std::{borrow::Cow, collections::HashSet, path::Path};

use kogu_tool::{
    Choice, Clip, Confidence, Content, Control, Fact, Field, Group, Info, Input, Language, Problem,
    Recognition, Report, Table, Tone, Tool, format,
};

use crate::{
    grid::{Cell, Grid, SHOWN_ROWS},
    write,
};
use delimited::Reader;

/// The largest file, in bytes. The table needs a multiple of the size in memory.
const FILE_LIMIT: u64 = 50_000_000;
/// The most columns. The window draws all columns of a row.
const COLUMN_LIMIT: usize = 1000;
/// The most values. A value needs up to 80 bytes in memory in addition to its text.
const CELL_LIMIT: usize = 5_000_000;
/// The part of a text that shows whether its commas belong to sentences, in bytes.
const SENTENCE_HEAD: usize = 4096;
/// The most lines that a sentence names.
const SHOWN_LINES: usize = 5;
/// The number of rows between two checks for a cancellation.
const CHECK_INTERVAL: usize = 1000;

const SEPARATORS: &[Choice] = &[
    Choice::new("detect", "Detect"),
    Choice::new("comma", "Comma"),
    Choice::new("tab", "Tab"),
    Choice::new("semicolon", "Semicolon"),
    Choice::new("pipe", "Pipe"),
];
const FORMS: &[Choice] = &[
    write::CSV,
    write::TSV,
    write::JSON,
    write::JSON_LINES,
    write::YAML,
    write::MARKDOWN,
    write::HTML,
    write::SQL,
];

const EXAMPLE: &str = "\
id,name,email,city,score,member,joined
1,Mira Okafor,mira@example.com,\"Lisbon, Portugal\",91.5,true,2024-03-18
2,Theo Lindqvist,theo@example.com,Uppsala,78,false,2025-11-02
3,佐倉 ひなた,hinata@example.com,札幌市,,true,2023-07-30
4,Noor Haddad,noor@example.com,Lyon,85.25,true,2026-01-09
";

static INFO: Info = Info {
    id: "table",
    name: "Table",
    summary: "View and convert CSV, TSV, and JSON tables",
    group: Group::Data,
    keywords: &[
        "csv",
        "tsv",
        "excel",
        "spreadsheet",
        "markdown",
        "insert",
        "json lines",
        "html",
        "yaml",
    ],
    icon: "table",
    contacts: None,
};

/// Shows and converts tables.
pub(crate) struct TableTool;

impl Tool for TableTool {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn fields(&self, input: &Input) -> Vec<Field> {
        let mut fields = vec![
            Field::content("source", "Table", Language::Plain)
                .hint("Paste CSV, TSV, or JSON, or choose a file"),
            Field::choice("to", "Convert to", FORMS).preselect(write::JSON.id),
            Field::choice("separator", "Separator", SEPARATORS),
            Field::switch("has_header", "First row has names", true),
            Field::line("columns", "Columns")
                .hint("name, email=mail")
                .help("Lists the columns in their new order. Write old=new to rename a column.")
                .optional(),
        ];
        if input.choice("to") == write::SQL.id {
            fields.push(write::table_field());
        }
        fields
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        let content = input.content("source");
        let (text, encoding) = load(content).map_err(|problem| problem.in_field("source"))?;
        control.check()?;
        let separator = match input.choice("separator") {
            "comma" => Some(b','),
            "tab" => Some(b'\t'),
            "semicolon" => Some(b';'),
            "pipe" => Some(b'|'),
            _ => None,
        };
        let has_header = input.is_on("has_header");
        let mut source = read(&text, separator, has_header, control).map_err(|mut problem| {
            // The field shows only the name of a file, so it has no such position.
            if matches!(content, Content::File(_)) {
                problem.place = None;
            }
            problem.in_field("source")
        })?;
        if let Some(encoding) = encoding {
            source.facts.push(Fact::new("Encoding", encoding.name));
            if encoding.has_errors {
                source.cautions.push(
                    "Some bytes are no characters in the encoding, so the table contains � for \
                     them."
                        .to_owned(),
                );
            }
        }
        source.grid = columns::select(source.grid, input.text("columns"))
            .map_err(|problem| problem.in_field("columns"))?;
        control.check()?;
        source.cautions.extend(formula_names(&source.grid.names));
        source.cautions.extend(formulas(&source));

        let mut grid = source.grid;
        let mut shown = grid.show("Rows", SHOWN_ROWS);
        let form = input.choice("to");
        let write =
            |grid: &Grid| write::add_to(Report::new(), grid, form, input.text("table"), control);
        let (written, size) = if source.has_types {
            write(&grid)?
        } else {
            // CSV has no types, so its values keep their text.
            let text = [write::CSV.id, write::TSV.id].contains(&form);
            let text = text.then(|| write(&grid)).transpose()?;
            columns::convert(&mut grid.rows, grid.names.len());
            add_types(&mut shown, grid.show("", SHOWN_ROWS));
            text.map_or_else(|| write(&grid), Ok)?
        };

        let mut report = Report::new();
        if grid.rows.len() > SHOWN_ROWS {
            source.cautions.push(format!(
                "The table shows the first {} of {}.",
                format::number(SHOWN_ROWS as u64),
                format::count(grid.rows.len(), "row")
            ));
        }
        for caution in source.cautions {
            report = report.note(Tone::Caution, caution);
        }
        report.push(shown);
        report.parts.extend(written.parts);
        let mut facts = vec![
            Fact::new("Rows", format::number(grid.rows.len() as u64)),
            Fact::new("Columns", format::number(grid.names.len() as u64)),
        ];
        facts.append(&mut source.facts);
        facts.push(size);
        report = report.facts("", facts);
        report.push(columns::statistics(&grid, control)?);
        Ok(report)
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        match clip {
            Clip::Text(text) => {
                let (confidence, description) = describe(text)?;
                let input = Input::new("").with("source", text);
                Some(Recognition::new(confidence, description, input))
            }
            Clip::Paths([path]) => {
                let description = describe_file(path)?;
                let input = Input::new("").with("source", vec![path.clone()]);
                Some(Recognition::new(Confidence::Likely, description, input))
            }
            _ => None,
        }
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        Some(Input::new(mode).with("source", EXAMPLE))
    }
}

/// The encoding of a file.
struct FileEncoding {
    name: String,
    has_errors: bool,
}

/// Returns the text without a mark at its start, and the encoding of a file.
fn load(content: Content<'_>) -> Result<(Cow<'_, str>, Option<FileEncoding>), Problem> {
    match content {
        Content::Text(text) => Ok((Cow::Borrowed(text), None)),
        Content::File(_) => {
            let decoded = decode::decode(&content.bytes(FILE_LIMIT)?)?;
            let encoding = FileEncoding {
                name: decoded.encoding,
                has_errors: decoded.has_errors,
            };
            Ok((Cow::Owned(decoded.text), Some(encoding)))
        }
    }
}

/// Takes the side and the order of the values from a table with types. The texts stay.
fn add_types(shown: &mut Table, typed: Table) {
    shown.columns = typed.columns;
    for (row, typed) in shown.rows.iter_mut().zip(typed.rows) {
        for (cell, typed) in row.iter_mut().zip(typed) {
            cell.order = typed.order;
        }
    }
}

/// The rows of the user with their positions.
#[derive(Debug, Default)]
struct Source {
    grid: Grid,
    /// Whether the text has types, as JSON has.
    has_types: bool,
    /// The line of each row, or the number of its item in JSON.
    positions: Vec<usize>,
    /// What the positions count, such as `line`.
    unit: &'static str,
    facts: Vec<Fact>,
    /// Sentences about values that the user must look at.
    cautions: Vec<String>,
}

fn read(
    text: &str,
    separator: Option<u8>,
    has_header: bool,
    control: &Control,
) -> Result<Source, Problem> {
    if text
        .trim_matches(['\u{feff}', ' ', '\n', '\r', '\t'])
        .is_empty()
    {
        return Err(Problem::new("The text contains no row.").hint("Paste a table with values."));
    }
    // A pasted text can start with a mark too.
    let (text, offset) = match text.strip_prefix('\u{feff}') {
        Some(rest) => (rest, '\u{feff}'.len_utf8()),
        None => (text, 0),
    };
    if separator.is_none() && json::is_json(text) {
        let form = Fact::new("Form", "JSON");
        let rows = json::read(text).map_err(|mut problem| {
            let place = problem.place.take();
            problem.place = place.map(|place| place.start + offset..place.end + offset);
            problem
        })?;
        return Ok(match rows {
            json::Rows::Named(grid, duplicates) => Source {
                has_types: true,
                positions: (1..=grid.rows.len()).collect(),
                unit: "item",
                facts: vec![form],
                cautions: duplicates.caution().into_iter().collect(),
                grid,
            },
            json::Rows::Arrays(rows) => {
                let rows = rows.into_iter().zip(1..).map(|(row, item)| (item, row));
                let mut source = arrange(rows.collect(), "item", has_header)?;
                source.has_types = true;
                source.facts.push(form);
                source
            }
        });
    }
    let found = separator.or_else(|| delimited::detect(text));
    let mut reader = Reader::new(text, found.unwrap_or(b','));
    reader.skip_directive();
    let mut rows = Vec::new();
    let mut values = 0;
    for record in reader.by_ref() {
        if rows.len() % CHECK_INTERVAL == 0 {
            control.check()?;
        }
        values += record.values.len();
        if values > CELL_LIMIT {
            return Err(too_many_values());
        }
        let cells = record.values.into_iter().map(Cell::Text);
        rows.push((record.line, cells.collect()));
    }
    if let Some((start, line)) = reader.open_quote {
        let line = format::number(line as u64);
        let start = start + offset;
        return Err(
            Problem::new(format!("The quotation mark in line {line} has no end."))
                .hint("Add the second mark, or write a mark inside a value as \"\".")
                .at(start..start + 1),
        );
    }
    let blank_lines = reader.blank_lines;
    let mut source = arrange(rows, "line", has_header)?;
    let name = found.map_or_else(|| "None".to_owned(), delimited::name);
    source.facts.push(Fact::new("Separator", name));
    if blank_lines > 0 {
        let number = format::number(blank_lines as u64);
        let fact = Fact::new("Blank lines", number).note("They are no rows.");
        source.facts.push(fact);
    }
    Ok(source)
}

/// Gives each column a name, and each row the same number of values.
fn arrange(
    mut rows: Vec<(usize, Vec<Cell>)>,
    unit: &'static str,
    has_header: bool,
) -> Result<Source, Problem> {
    let first = rows.first().map_or(0, |(_, row)| row.len());
    let width = rows.iter().map(|(_, row)| row.len()).max().unwrap_or(0);
    if width > COLUMN_LIMIT {
        return Err(too_many_columns(width));
    }
    if width.saturating_mul(rows.len()) > CELL_LIMIT {
        return Err(too_many_values());
    }
    let uneven = rows.iter().filter(|(_, row)| row.len() != first);
    let uneven: Vec<_> = uneven.map(|(position, _)| *position).collect();
    let mut cautions = Vec::new();
    if !uneven.is_empty() {
        cautions.push(format!(
            "{} not have {}: {}. The missing values are empty.",
            subject(uneven.len(), "row", "does", "do"),
            format::count(first, "value"),
            list(&uneven, unit),
        ));
    }
    let header = if has_header && !rows.is_empty() {
        rows.remove(0).1
    } else {
        Vec::new()
    };
    let (names, changes) = name_columns(&header, width);
    if has_header && changes > 0 {
        cautions.push(format!(
            "{} a new name, because the name was empty or not unique.",
            subject(changes, "column", "has", "have"),
        ));
    }
    let (positions, mut rows): (Vec<_>, Vec<_>) = rows.into_iter().unzip();
    for row in &mut rows {
        row.resize(width, Cell::text(""));
    }
    Ok(Source {
        grid: Grid { names, rows },
        has_types: false,
        positions,
        unit,
        facts: Vec::new(),
        cautions,
    })
}

/// Returns a different name for each column, and the number of names that differ from
/// the first row.
fn name_columns(header: &[Cell], width: usize) -> (Vec<String>, usize) {
    let mut used: HashSet<String> = HashSet::new();
    let mut changes = 0;
    let mut names = Vec::with_capacity(width);
    for index in 0..width {
        let wanted = header.get(index).map_or("", Cell::as_str).trim();
        let base = if wanted.is_empty() {
            format!("column_{}", index + 1)
        } else {
            wanted.to_owned()
        };
        let mut name = base.clone();
        let mut number = 2;
        while !used.insert(name.clone()) {
            name = format!("{base}_{number}");
            number += 1;
        }
        changes += usize::from(name != wanted);
        names.push(name);
    }
    (names, changes)
}

/// Describes the names of columns that a spreadsheet runs as a formula.
fn formula_names(names: &[String]) -> Option<String> {
    let count = names.iter().filter(|name| is_formula(name)).count();
    let first = names.iter().position(|name| is_formula(name))? + 1;
    Some(format!(
        "{} with =, +, -, or @. A spreadsheet can run such a name as a formula. The first one is \
         column {first}. Kogu does not change the names.",
        subject(count, "column name", "starts", "start"),
    ))
}

/// Describes the values that a spreadsheet runs as a formula.
fn formulas(source: &Source) -> Option<String> {
    let mut positions = Vec::new();
    let mut count = 0;
    let mut first_column = "";
    for (row, position) in source.grid.rows.iter().zip(&source.positions) {
        for (cell, name) in row.iter().zip(&source.grid.names) {
            if matches!(cell, Cell::Text(text) if is_formula(text)) {
                if count == 0 {
                    first_column = name;
                }
                count += 1;
                if positions.last() != Some(position) {
                    positions.push(*position);
                }
            }
        }
    }
    (count > 0).then(|| {
        format!(
            "{} with =, +, -, or @: {}. A spreadsheet can run such a value as a formula. The first \
             one is in the column {first_column}. Kogu does not change the values.",
            subject(count, "value", "starts", "start"),
            list(&positions, source.unit),
        )
    })
}

fn is_formula(text: &str) -> bool {
    // A single sign often stands for an empty value.
    let has_more = text.trim_end().chars().nth(1).is_some();
    text.starts_with(['=', '+', '-', '@', '\t', '\r'])
        && has_more
        && text.trim().parse::<f64>().is_err()
}

/// Returns a number with its noun and its verb, such as `2 rows do`.
fn subject(count: usize, noun: &str, one: &str, many: &str) -> String {
    let verb = if count == 1 { one } else { many };
    format!("{} {verb}", format::count(count, noun))
}

/// Returns the first positions, such as `lines 3, 7, and 12 more`.
fn list(positions: &[usize], unit: &str) -> String {
    let ending = if positions.len() == 1 { "" } else { "s" };
    let shown = positions.iter().take(SHOWN_LINES);
    let shown: Vec<_> = shown.map(|line| format::number(*line as u64)).collect();
    let mut text = format!("{unit}{ending} {}", shown.join(", "));
    if positions.len() > SHOWN_LINES {
        let more = format::number((positions.len() - SHOWN_LINES) as u64);
        text.push_str(&format!(", and {more} more"));
    }
    text
}

fn too_many_columns(columns: usize) -> Problem {
    Problem::new(format!(
        "The table has more than {} columns: {}.",
        format::number(COLUMN_LIMIT as u64),
        format::number(columns as u64)
    ))
    .hint("Check the separator, or use a part of the table.")
}

fn too_many_values() -> Problem {
    let limit = format::number(CELL_LIMIT as u64);
    Problem::new(format!("The table has more than {limit} values."))
        .hint("Divide the file into smaller parts.")
}

/// Describes a text whose rows all have the same number of values.
fn describe(text: &str) -> Option<(Confidence, String)> {
    let text = text.trim_start_matches('\u{feff}');
    if json::is_json(text) {
        let rest = text.trim_start().strip_prefix('[')?.trim_start();
        // The tool for JSON is the first choice for such a text.
        return rest
            .starts_with(['{', '['])
            .then(|| (Confidence::Possible, "Table in JSON".to_owned()));
    }
    if delimited::is_markdown(text) {
        return None;
    }
    let separator = delimited::detect(text)?;
    let shape = delimited::shape(text, separator);
    if shape.rows < 2 || shape.columns < 2 || shape.regular != shape.rows || shape.is_open {
        return None;
    }
    // The semicolons of "let a = 1;" end the lines of a program.
    if shape.is_ending {
        return None;
    }
    // "Hello, Ada" and "f(a, b)" have a space after each comma.
    let head = &text[..text.floor_char_boundary(SENTENCE_HEAD)];
    let is_sentence = separator == b',' && head.matches(',').count() == head.matches(", ").count();
    let confidence = if is_sentence {
        Confidence::Possible
    } else {
        Confidence::Likely
    };
    let form = match separator {
        b',' => "CSV".to_owned(),
        b'\t' => "TSV".to_owned(),
        _ => format!("Table with the separator {}", char::from(separator)),
    };
    let mut description = format!("{form}, {}", format::count(shape.columns, "column"));
    if shape.is_complete {
        description.push_str(&format!(", {}", format::count(shape.rows - 1, "row")));
    }
    Some((confidence, description))
}

fn describe_file(path: &Path) -> Option<&'static str> {
    let extension = path.extension()?.to_ascii_lowercase();
    match extension.to_str()? {
        "csv" => Some("CSV file"),
        "tsv" | "tab" => Some("TSV file"),
        "jsonl" | "ndjson" => Some("JSON Lines file"),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
