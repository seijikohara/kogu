//! Finds the types and the statistics of columns, and selects columns.

use std::{cmp::Ordering, collections::HashSet, ops::Range};

use jiff::{Timestamp, civil};
use kogu_tool::{Column, Control, Problem, Table, format};

use crate::grid::{Cell, Grid, is_number};

/// The most digits before the decimal point of a number. Many readers of JSON round a
/// longer number, so a column with longer identifiers stays a text.
const NUMBER_DIGITS: usize = 15;
/// The most significant digits of a number with a fraction or with an exponent. A
/// 64-bit number of IEEE 754 keeps no more digits.
const SIGNIFICANT_DIGITS: usize = 17;
/// The longest smallest or largest text in the statistics, in characters.
const SHOWN_LENGTH: usize = 60;
/// The most names in the text of a problem.
const SHOWN_NAMES: usize = 8;

/// The type of all values in a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Type {
    Empty,
    Integer,
    Decimal,
    Boolean,
    Date,
    DateTime,
    Text,
    Json,
    Mixed,
}

impl Type {
    fn of(cell: &Cell) -> Self {
        match cell {
            Cell::Missing => Self::Empty,
            Cell::Text(text) if text.trim().is_empty() => Self::Empty,
            Cell::Text(text) => Self::of_text(text.trim()),
            Cell::Number(number) if number.contains(['.', 'e', 'E']) => Self::Decimal,
            Cell::Number(_) => Self::Integer,
            Cell::Boolean(_) => Self::Boolean,
            Cell::Json(_) => Self::Json,
        }
    }

    fn of_text(text: &str) -> Self {
        const DATE_LENGTH: usize = "2026-01-01".len();
        let is_date = |text: &str| {
            text.starts_with(|c: char| c.is_ascii_digit()) && text.parse::<civil::Date>().is_ok()
        };
        match text.split_at_checked(DATE_LENGTH) {
            Some((date, "")) if is_date(date) => Self::Date,
            Some((date, time)) if time.starts_with(['T', ' ']) && is_date(date) => {
                let is_time =
                    text.parse::<civil::DateTime>().is_ok() || text.parse::<Timestamp>().is_ok();
                if is_time { Self::DateTime } else { Self::Text }
            }
            _ => Self::Text,
        }
    }

    /// Returns the type of a column that contains both types.
    fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Empty, only) | (only, Self::Empty) => only,
            (one, other) if one == other => one,
            (Self::Integer | Self::Decimal, Self::Integer | Self::Decimal) => Self::Decimal,
            (Self::Date | Self::DateTime, Self::Date | Self::DateTime) => Self::DateTime,
            (
                Self::Date | Self::DateTime | Self::Text,
                Self::Date | Self::DateTime | Self::Text,
            ) => Self::Text,
            _ => Self::Mixed,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Empty => "Empty",
            Self::Integer => "Integer",
            Self::Decimal => "Decimal",
            Self::Boolean => "Boolean",
            Self::Date => "Date",
            Self::DateTime => "Date and time",
            Self::Text => "Text",
            Self::Json => "JSON",
            Self::Mixed => "Mixed",
        }
    }
}

/// Changes the texts of a column into numbers or truth values if all of them have the
/// form. An empty text in such a column becomes a missing value.
pub(crate) fn convert(rows: &mut [Vec<Cell>], width: usize) {
    for column in 0..width {
        let mut texts = rows.iter().filter_map(|row| match &row[column] {
            Cell::Text(text) => Some(text.trim()).filter(|text| !text.is_empty()),
            _ => None,
        });
        if texts.clone().next().is_none() {
            continue;
        }
        let new: fn(&str) -> Cell = if texts.clone().all(is_short_number) {
            |text| Cell::number(text)
        } else if texts.all(|text| boolean(text).is_some()) {
            |text| boolean(text).map_or(Cell::Missing, Cell::Boolean)
        } else {
            continue;
        };
        for row in rows.iter_mut() {
            if let Cell::Text(text) = &row[column] {
                let text = text.trim();
                row[column] = if text.is_empty() {
                    Cell::Missing
                } else {
                    new(text)
                };
            }
        }
    }
}

fn is_short_number(text: &str) -> bool {
    let unsigned = text.trim_start_matches('-');
    let (mantissa, exponent) = unsigned
        .split_once(['e', 'E'])
        .map_or((unsigned, None), |(mantissa, exponent)| {
            (mantissa, Some(exponent))
        });
    let whole = mantissa.split('.').next().unwrap_or_default();
    let digits = mantissa.trim_start_matches(['0', '.']);
    let digits = digits.bytes().filter(u8::is_ascii_digit).count();
    // "1E5" is often a code, and "1.5E5" and "1E+5" are numbers.
    let is_code =
        mantissa == whole && exponent.is_some_and(|exponent| !exponent.starts_with(['+', '-']));
    is_number(text) && !is_code && whole.len() <= NUMBER_DIGITS && digits <= SIGNIFICANT_DIGITS
}

fn boolean(text: &str) -> Option<bool> {
    if text.eq_ignore_ascii_case("true") {
        Some(true)
    } else if text.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

/// Creates a table with the type and the statistics of each column.
///
/// # Errors
///
/// Returns a problem if the user canceled the tool.
pub(crate) fn statistics(grid: &Grid, control: &Control) -> Result<Table, Problem> {
    let mut table = Table {
        title: "Columns".to_owned(),
        columns: vec![
            Column::new("Column"),
            Column::new("Type"),
            Column::number("Empty"),
            Column::number("Different"),
            Column::new("Smallest"),
            Column::new("Largest"),
        ],
        rows: Vec::new(),
    };
    for (column, name) in grid.names.iter().enumerate() {
        control.check()?;
        let mut all = Type::Empty;
        let mut empty = 0;
        let mut different = HashSet::new();
        let mut range: Option<(&Cell, &Cell)> = None;
        for cell in grid.rows.iter().map(|row| &row[column]) {
            let own = Type::of(cell);
            if own == Type::Empty {
                empty += 1;
                continue;
            }
            all = all.join(own);
            different.insert(cell.as_str());
            range = Some(match range {
                None => (cell, cell),
                Some((low, _)) if compare(cell, low) == Ordering::Less => {
                    (cell, range.map_or(cell, |(_, high)| high))
                }
                Some((low, high)) if compare(cell, high) == Ordering::Greater => (low, cell),
                Some(range) => range,
            });
        }
        let has_order = !matches!(all, Type::Empty | Type::Boolean | Type::Json | Type::Mixed);
        let (low, high) = range.filter(|_| has_order).unzip();
        let count =
            |count: usize| kogu_tool::Cell::ordered(format::number(count as u64), count as f64);
        table.rows.push(vec![
            name.as_str().into(),
            all.name().into(),
            count(empty),
            count(different.len()),
            low.map(shorten).unwrap_or_default().into(),
            high.map(shorten).unwrap_or_default().into(),
        ]);
    }
    Ok(table)
}

fn compare(left: &Cell, right: &Cell) -> Ordering {
    let number = |cell: &Cell| match cell {
        Cell::Number(number) => number.parse::<f64>().ok(),
        _ => None,
    };
    match (number(left), number(right)) {
        (Some(left), Some(right)) => left.total_cmp(&right),
        _ => left.as_str().cmp(right.as_str()),
    }
}

fn shorten(cell: &Cell) -> String {
    let text = cell.as_str();
    match text.char_indices().nth(SHOWN_LENGTH) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

/// A column that the user selected.
#[derive(Debug, PartialEq, Eq)]
struct Selection {
    name: String,
    new_name: String,
    /// The position of the name in the text of the user.
    place: Range<usize>,
}

/// Keeps the columns in the text, such as `name, email=mail`, in their order. The name
/// after `=` is the new one.
///
/// # Errors
///
/// Returns a problem with the position if a column does not exist, or if two columns get
/// the same name.
pub(crate) fn select(grid: Grid, text: &str) -> Result<Grid, Problem> {
    let selections = parse(text)?;
    if selections.is_empty() {
        return Ok(grid);
    }
    let mut indexes = Vec::with_capacity(selections.len());
    let mut names = HashSet::new();
    for selection in &selections {
        let index = grid.names.iter().position(|name| *name == selection.name);
        let index = index.or_else(|| {
            let lower = selection.name.to_lowercase();
            grid.names
                .iter()
                .position(|name| name.to_lowercase() == lower)
        });
        let index = index.ok_or_else(|| {
            let mut known = grid.names[..grid.names.len().min(SHOWN_NAMES)].join(", ");
            if grid.names.len() > SHOWN_NAMES {
                known.push_str(", and more");
            }
            Problem::new(format!("The table has no column {}.", selection.name))
                .hint(format!("Use the names of the table: {known}."))
                .at(selection.place.clone())
        })?;
        indexes.push(index);
        if !names.insert(selection.new_name.as_str()) {
            return Err(
                Problem::new(format!("Two columns have the name {}.", selection.new_name))
                    .hint("Write =, and a new name after one of them.")
                    .at(selection.place.clone()),
            );
        }
    }
    let rows = grid.rows.into_iter();
    let rows = rows.map(|row| indexes.iter().map(|index| row[*index].clone()).collect());
    Ok(Grid {
        rows: rows.collect(),
        names: selections
            .into_iter()
            .map(|selection| selection.new_name)
            .collect(),
    })
}

/// Reads the selection. A name with a comma or an equals sign has quotation marks.
fn parse(text: &str) -> Result<Vec<Selection>, Problem> {
    let mut selections = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let end = start + end_of(&text[start..], ',');
        let item = &text[start..end];
        let sign = end_of(item, '=');
        let name = unquote(&item[..sign]);
        let new_name = unquote(item.get(sign + 1..).unwrap_or_default());
        let left = start + item.len() - item.trim_start().len();
        let place = left..left + item.trim().len();
        if !name.is_empty() {
            selections.push(Selection {
                new_name: if new_name.is_empty() {
                    name.clone()
                } else {
                    new_name
                },
                name,
                place,
            });
        } else if !item.trim().is_empty() {
            return Err(Problem::new("A name is missing before the equals sign.")
                .hint("Write the name of the table first, such as email=mail.")
                .at(place));
        }
        start = end + 1;
    }
    Ok(selections)
}

/// Returns the position of the character outside quotation marks, or the length.
fn end_of(text: &str, end: char) -> usize {
    let mut is_quoted = false;
    let position = text.find(|character| {
        is_quoted ^= character == '"';
        character == end && !is_quoted
    });
    position.unwrap_or(text.len())
}

fn unquote(text: &str) -> String {
    let text = text.trim();
    let inner = text
        .strip_prefix('"')
        .and_then(|text| text.strip_suffix('"'));
    inner.map_or_else(|| text.to_owned(), |inner| inner.replace("\"\"", "\""))
}

#[cfg(test)]
#[path = "columns_tests.rs"]
mod tests;
