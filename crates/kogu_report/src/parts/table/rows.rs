//! The selection and the order of the rows.

use std::{cmp::Ordering, sync::Arc};

use kogu_tool::{Cell, Table};
use regex::RegexBuilder;

/// The column that decides the order of the rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Order {
    pub column: usize,
    pub is_descending: bool,
}

/// Returns the numbers of the rows that contain the query, in the order of a column.
pub fn arrange(table: &Table, query: &str, order: Option<Order>) -> Arc<[u32]> {
    let mut rows: Vec<u32> = (0..).take(table.rows.len()).collect();
    if !query.is_empty() {
        let pattern = RegexBuilder::new(&regex::escape(query))
            .case_insensitive(true)
            .build();
        // A pattern without operators fails only if it is too long. No cell contains it.
        let is_match = |cell: &Cell| {
            pattern
                .as_ref()
                .is_ok_and(|pattern| pattern.is_match(&cell.text))
        };
        rows.retain(|row| table.rows[*row as usize].iter().any(is_match));
    }
    if let Some(order) = order {
        let cell = |row: &u32| table.rows[*row as usize].get(order.column);
        // Rows with equal values keep the order of the tool in both directions.
        rows.sort_by(|left, right| {
            let result = compare(cell(left), cell(right));
            if order.is_descending {
                result.reverse()
            } else {
                result
            }
        });
    }
    rows.into()
}

/// Compares the numbers, and the texts of cells without a number. A number is before a text.
fn compare(left: Option<&Cell>, right: Option<&Cell>) -> Ordering {
    let (Some(left), Some(right)) = (left, right) else {
        return left.is_some().cmp(&right.is_some());
    };
    match (left.order, right.order) {
        (Some(left), Some(right)) => left.total_cmp(&right),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => {
            let order = small_letters(&left.text).cmp(small_letters(&right.text));
            order.then_with(|| left.text.cmp(&right.text))
        }
    }
}

fn small_letters(text: &str) -> impl Iterator<Item = char> {
    text.chars().flat_map(char::to_lowercase)
}

#[cfg(test)]
mod tests {
    use kogu_tool::Column;

    use super::*;

    #[test]
    fn numbers_decide_the_order_before_texts() {
        let size = |text: &str, order| vec![Cell::ordered(text, order)];
        let table = Table {
            title: String::new(),
            columns: vec![Column::number("Size")],
            rows: vec![
                size("10 KB", 10_000.),
                size("9 bytes", 9.),
                vec!["none".into()],
                vec![],
                size("1 MB", 1_000_000.),
            ],
        };
        let order = |is_descending| {
            Some(Order {
                column: 0,
                is_descending,
            })
        };
        assert_eq!(*arrange(&table, "", None), [0, 1, 2, 3, 4]);
        assert_eq!(*arrange(&table, "", order(false)), [3, 1, 0, 4, 2]);
        assert_eq!(*arrange(&table, "", order(true)), [2, 4, 0, 1, 3]);
        assert_eq!(*arrange(&table, "b", order(true)), [4, 0, 1]);
        assert_eq!(*arrange(&table, ".", None), [0; 0]);
    }

    #[test]
    fn small_and_capital_letters_are_equal() {
        let names = ["beta", "Alpha", "alpha", "Beta"];
        let table = Table {
            title: String::new(),
            columns: vec![Column::new("Name")],
            rows: names.map(|name| vec![name.into()]).to_vec(),
        };
        let order = Some(Order {
            column: 0,
            is_descending: false,
        });
        assert_eq!(*arrange(&table, "", order), [1, 2, 3, 0]);
        assert_eq!(*arrange(&table, "ALPHA", None), [1, 2]);
    }
}
