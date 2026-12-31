//! Creates rows of invented data.

mod kinds;
mod locale;
mod pattern;
mod random;

use std::collections::HashSet;

use kogu_tool::{
    Choice, Control, Fact, Field, Group, Info, Input, Pair, Problem, Report, Tone, Tool, Trigger,
    format,
};

use crate::{
    grid::{Cell, Grid},
    write::{self, TEXT_LIMIT, Writer, Written},
};
use kinds::{Kind, Place};
use locale::Locale;

/// The rows in the window. The text contains all rows.
const SHOWN_ROWS: usize = 200;
const DEFAULT_ROWS: i64 = 20;
const MOST_ROWS: i64 = 100_000;
/// The most columns. All rows with all columns stay in memory.
const COLUMN_LIMIT: usize = 50;

const NAMES: &[&str] = &[
    "id",
    "name",
    "email",
    "phone",
    "company",
    "address",
    "city",
    "country",
    "amount",
    "active",
    "created_at",
];
/// The columns if the user has none.
const DEFAULT_COLUMNS: &[(&str, &str)] = &[
    ("id", "id"),
    ("name", "name"),
    ("email", "email"),
    ("created_at", "date and time"),
];
const EXAMPLE_COLUMNS: &[(&str, &str)] = &[
    ("id", "id 1001"),
    ("name", "name"),
    ("email", "email"),
    ("city", "city"),
    ("plan", "choice free|team|business"),
    ("amount", "decimal 0..500"),
    ("active", "boolean"),
    ("joined", "date 2026-01-01..2026-12-31"),
    ("code", r"pattern [A-Z]{3}-\d{4}"),
];
const LOCALES: &[Choice] = &[
    Choice::new("en", "English"),
    Choice::new("ja", "Japanese"),
    Choice::new("fr", "French"),
    Choice::new("de", "German"),
    Choice::new("es", "Spanish"),
];
const FORMS: &[Choice] = &[
    write::CSV,
    write::TSV,
    write::JSON,
    write::JSON_LINES,
    write::YAML,
    write::SQL,
];

static INFO: Info = Info {
    id: "test-data",
    name: "Test Data",
    summary: "Create rows of invented data",
    group: Group::Data,
    keywords: &[
        "fake",
        "faker",
        "mock",
        "sample",
        "dummy",
        "random",
        "generator",
        "csv",
        "insert",
        "seed",
    ],
    icon: "dices",
    contacts: None,
};

/// Creates invented rows.
pub(crate) struct TestData;

impl Tool for TestData {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn fields(&self, input: &Input) -> Vec<Field> {
        let mut fields = vec![
            Field::pairs("columns", "Columns", NAMES, kinds::SUGGESTIONS).help(
                "Each row has the name of a column and its type. An empty list creates id, name, \
                 email, and created_at.",
            ),
            Field::number("rows", "Rows", DEFAULT_ROWS, 1, MOST_ROWS),
            Field::choice("locale", "Language", LOCALES),
            Field::choice("to", "Format", FORMS),
            Field::line("seed", "Seed")
                .hint("Any text")
                .help("The same seed creates the same rows. An empty seed creates new rows.")
                .optional(),
        ];
        if input.choice("to") == write::SQL.id {
            fields.push(write::table_field());
        }
        fields
    }

    fn trigger(&self, _: &Input) -> Trigger {
        Trigger::Again { label: "Generate" }
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        let columns: Vec<_> = input.pairs("columns").collect();
        let columns = if columns.is_empty() {
            DEFAULT_COLUMNS
        } else {
            &columns
        };
        let columns = read(columns).map_err(|problem| problem.in_field("columns"))?;
        let seed = match input.text("seed").trim() {
            "" => random::new_seed(),
            seed => seed.to_owned(),
        };
        let rows = usize::try_from(input.number("rows")).unwrap_or_default();
        let locale = Locale::of(input.choice("locale"));
        let form = input.choice("to");
        let writer = |grid: &Grid| Writer::new(grid, form, input.text("table"), TEXT_LIMIT);
        let (grid, written) = create(columns, rows, locale, &seed, writer, control)
            .map_err(|problem| problem.in_field("columns"))?;

        let mut report = Report::new();
        if written.rows < rows {
            let created = format::number(written.rows as u64);
            let all = format::count(rows, "row");
            let limit = format::bytes(TEXT_LIMIT as u64);
            let text = format!(
                "The tool created {created} of {all}, because the text can have {limit} at most."
            );
            report = report.note(Tone::Caution, text);
        }
        let rows = written.rows;
        if rows > SHOWN_ROWS {
            let shown = format::number(SHOWN_ROWS as u64);
            let all = format::count(rows, "row");
            let text = format!("The table shows the first {shown} of {all}.");
            report = report.note(Tone::Plain, text);
        }
        report.push(grid.show("Rows", SHOWN_ROWS));
        let (report, size) = write::add_written(report, &grid, form, written);
        let facts = vec![
            Fact::new("Rows", format::number(rows as u64)),
            Fact::new("Seed", seed).note("Use the seed to create the same rows again."),
            size,
        ];
        Ok(report.facts("", facts))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        let columns = EXAMPLE_COLUMNS.iter();
        let columns: Vec<_> = columns
            .map(|(name, kind)| Pair::new(*name, *kind))
            .collect();
        Some(Input::new(mode).with("columns", columns))
    }
}

/// Reads the types of the columns.
///
/// # Errors
///
/// Returns a problem with the name of the wrong column.
fn read(columns: &[(&str, &str)]) -> Result<Vec<(String, Kind)>, Problem> {
    if columns.len() > COLUMN_LIMIT {
        return Err(
            Problem::new(format!("The list has more than {COLUMN_LIMIT} columns."))
                .hint("Remove some columns."),
        );
    }
    let mut names = HashSet::new();
    let columns = columns.iter().map(|(name, kind)| {
        if !names.insert(*name) {
            return Err(Problem::new(format!("Two columns have the name {name}."))
                .hint("Change one of the names."));
        }
        let kind = Kind::parse(kind).map_err(|mut problem| {
            problem.message = format!("Column {name}: {}", problem.message);
            problem
        })?;
        Ok(((*name).to_owned(), kind))
    });
    columns.collect()
}

/// Creates and writes the rows until the text reaches its limit. A value depends on the
/// seed, on its row, and on its column, so more rows do not change the first ones.
///
/// # Errors
///
/// Returns a problem if the user canceled the tool, or if a value is too long.
fn create(
    columns: Vec<(String, Kind)>,
    rows: usize,
    locale: &'static Locale,
    seed: &str,
    writer: impl FnOnce(&Grid) -> Writer,
    control: &Control,
) -> Result<(Grid, Written), Problem> {
    let (names, kinds): (Vec<_>, Vec<_>) = columns.into_iter().unzip();
    let mut grid = Grid {
        names,
        rows: Vec::new(),
    };
    let mut writer = writer(&grid);
    for row in 0..rows {
        control.check()?;
        let cells = kinds.iter().enumerate().map(|(column, kind)| {
            kind.create(&Place {
                seed,
                row,
                column,
                locale,
            })
        });
        let cells = cells.collect::<Result<Vec<Cell>, _>>()?;
        if !writer.add(&cells) {
            break;
        }
        grid.rows.push(cells);
    }
    Ok((grid, writer.finish()))
}

#[cfg(test)]
mod tests;
