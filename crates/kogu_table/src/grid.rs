//! The rows that the tools read, create, and write.

use kogu_tool as tool;

/// The most rows in the window. The converted text can have more rows.
pub(crate) const SHOWN_ROWS: usize = 100_000;

/// One value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Cell {
    /// No value, such as `null` in JSON.
    #[default]
    Missing,
    /// A text.
    Text(String),
    /// A number with the digits of the source. The text is a valid number in JSON.
    Number(String),
    /// A truth value.
    Boolean(bool),
    /// An object or an array in compact JSON.
    Json(String),
}

impl Cell {
    /// Creates a text.
    pub fn text(text: impl Into<String>) -> Self {
        Self::Text(text.into())
    }

    /// Creates a number.
    pub fn number(number: impl ToString) -> Self {
        Self::Number(number.to_string())
    }

    /// Returns the value as a text without quotation marks.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Missing => "",
            Self::Text(text) | Self::Number(text) | Self::Json(text) => text,
            Self::Boolean(true) => "true",
            Self::Boolean(false) => "false",
        }
    }
}

/// A table with a name for each column.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Grid {
    /// The names of the columns. All names differ.
    pub names: Vec<String>,
    /// The rows. Each row has a value for each column.
    pub rows: Vec<Vec<Cell>>,
}

impl Grid {
    /// Creates the table for the window with the first rows.
    pub fn show(&self, title: &str, limit: usize) -> tool::Table {
        let rows = &self.rows[..self.rows.len().min(limit)];
        let is_number = |column: usize| {
            let mut values = rows.iter().map(|row| &row[column]);
            values.clone().any(|cell| matches!(cell, Cell::Number(_)))
                && values.all(|cell| matches!(cell, Cell::Number(_) | Cell::Missing))
        };
        let columns = self.names.iter().enumerate().map(|(index, name)| {
            if is_number(index) {
                tool::Column::number(name)
            } else {
                tool::Column::new(name)
            }
        });
        tool::Table {
            title: title.to_owned(),
            columns: columns.collect(),
            rows: rows
                .iter()
                .map(|row| row.iter().map(show_cell).collect())
                .collect(),
        }
    }
}

fn show_cell(cell: &Cell) -> tool::Cell {
    let order = match cell {
        Cell::Number(number) => number.parse().ok(),
        _ => None,
    };
    tool::Cell {
        text: cell.as_str().to_owned(),
        order,
        ..tool::Cell::default()
    }
}

/// Reports whether the text is a number in the syntax of JSON, such as `-1.5e3`. A text
/// such as `007` or `+1` is no number.
pub(crate) fn is_number(text: &str) -> bool {
    let text = text.strip_prefix('-').unwrap_or(text);
    let digits = |text: &str| text.bytes().take_while(u8::is_ascii_digit).count();
    let whole = digits(text);
    if whole == 0 || whole > 1 && text.starts_with('0') {
        return false;
    }
    let mut rest = &text[whole..];
    if let Some(fraction) = rest.strip_prefix('.') {
        let length = digits(fraction);
        if length == 0 {
            return false;
        }
        rest = &fraction[length..];
    }
    if let Some(exponent) = rest.strip_prefix(['e', 'E']) {
        let exponent = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
        let length = digits(exponent);
        return length > 0 && length == exponent.len();
    }
    rest.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The syntax is in RFC 8259, section 6.
    #[test]
    fn a_number_follows_the_syntax_of_json() {
        for text in ["0", "-0", "12", "1.50", "-1.5e3", "1E+9", "0.1"] {
            assert!(is_number(text), "{text}");
        }
        for text in [
            "", "-", "007", "+1", ".5", "1.", "1e", "1e+", "0x1", "1 ", "1,000", "NaN", "１",
        ] {
            assert!(!is_number(text), "{text}");
        }
    }

    #[test]
    fn a_column_with_numbers_and_gaps_sorts_as_numbers() {
        let grid = Grid {
            names: vec!["a".to_owned(), "b".to_owned(), "c".to_owned()],
            rows: vec![
                vec![Cell::number(10), Cell::text("x"), Cell::Missing],
                vec![Cell::Missing, Cell::number(1), Cell::Missing],
                vec![Cell::number(9), Cell::number(1), Cell::Missing],
            ],
        };
        let table = grid.show("Table", 2);
        assert_eq!(table.rows.len(), 2);
        let are_numbers: Vec<_> = table
            .columns
            .iter()
            .map(|column| column.is_number)
            .collect();
        assert_eq!(are_numbers, [true, false, false]);
        assert_eq!(table.rows[0][0].order, Some(10.0));
        assert_eq!(table.rows[1][0].order, None);
    }
}
