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

/// The hyphen and the minus sign.
const MINUS: [char; 2] = ['-', '\u{2212}'];

/// Compares the numbers, and the texts of cells without a number. A number is before a text.
fn compare(left: Option<&Cell>, right: Option<&Cell>) -> Ordering {
    let (Some(left), Some(right)) = (left, right) else {
        return left.is_some().cmp(&right.is_some());
    };
    let texts = || compare_texts(&left.text, &right.text);
    match (left.order, right.order) {
        (Some(first), Some(second)) => first.total_cmp(&second).then_with(|| {
            // Integers above 2^53 can have the same `f64`. The texts contain all digits.
            let are_negative = [left, right].map(|cell| cell.text.starts_with(MINUS));
            if are_negative == [true, true] {
                texts().reverse()
            } else {
                texts()
            }
        }),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => texts(),
    }
}

/// Compares texts like a reader: `Row 9` is before `row 10`.
fn compare_texts(left: &str, right: &str) -> Ordering {
    let (mut first, mut second) = (left, right);
    loop {
        let (first_digits, second_digits) = (digits(first), digits(second));
        if first_digits > 0 && second_digits > 0 {
            let (first_number, second_number);
            (first_number, first) = first.split_at(first_digits);
            (second_number, second) = second.split_at(second_digits);
            let order = compare_digits(first_number, second_number);
            if order.is_ne() {
                return order;
            }
            continue;
        }
        let (mut first_rest, mut second_rest) = (first.chars(), second.chars());
        let (Some(one), Some(other)) = (first_rest.next(), second_rest.next()) else {
            // Texts that differ only in capital letters or zeros need a fixed order.
            let order = first.len().cmp(&second.len());
            return order.then_with(|| left.cmp(right));
        };
        let order = one.to_lowercase().cmp(other.to_lowercase());
        if order.is_ne() {
            return order;
        }
        (first, second) = (first_rest.as_str(), second_rest.as_str());
    }
}

/// Returns the number of the digits at the start.
fn digits(text: &str) -> usize {
    text.bytes().take_while(u8::is_ascii_digit).count()
}

/// Compares whole numbers of any length.
fn compare_digits(left: &str, right: &str) -> Ordering {
    let [left, right] = [left, right].map(|digits| digits.trim_start_matches('0'));
    left.len().cmp(&right.len()).then_with(|| left.cmp(right))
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

    /// Sorts texts whose numbers have the same value after the conversion to `f64`.
    fn sorted(texts: &[&str], is_descending: bool) -> Vec<String> {
        let cell = |text: &&str| {
            let digits = text.replace(',', "").replace('\u{2212}', "-");
            vec![Cell::ordered(*text, digits.parse().unwrap())]
        };
        let table = Table {
            title: String::new(),
            columns: vec![Column::number("Number")],
            rows: texts.iter().map(cell).collect(),
        };
        let order = Some(Order {
            column: 0,
            is_descending,
        });
        let rows = arrange(&table, "", order);
        let text = |row: &u32| table.rows[*row as usize][0].text.clone();
        rows.iter().map(text).collect()
    }

    #[test]
    fn numbers_with_an_equal_rounded_value_keep_their_order() {
        let numbers = ["9007199254740993", "9007199254740992", "1", "0"];
        let expected = ["0", "1", "9007199254740992", "9007199254740993"];
        assert_eq!(sorted(&numbers, false), expected);
        assert_eq!(
            sorted(&numbers, true),
            ["9007199254740993", "9007199254740992", "1", "0"]
        );
        let grouped = ["9,007,199,254,740,993", "9,007,199,254,740,992"];
        assert_eq!(sorted(&grouped, false), [grouped[1], grouped[0]]);
        // The greater amount is the smaller number.
        for minus in ["-", "\u{2212}"] {
            let [large, small] =
                ["9007199254740993", "9007199254740992"].map(|digits| format!("{minus}{digits}"));
            assert_eq!(sorted(&[&small, &large], false), [&*large, &*small]);
            assert_eq!(sorted(&[&large, &small], true), [&*small, &*large]);
        }
    }

    #[test]
    fn the_numbers_in_a_text_decide_its_place() {
        let names = [
            "row 10",
            "Row 9",
            "row 010",
            "row",
            "row 9b",
            "row 99999999999999999999",
        ];
        let table = Table {
            title: String::new(),
            columns: vec![Column::new("Name")],
            rows: names.map(|name| vec![name.into()]).to_vec(),
        };
        let order = Some(Order {
            column: 0,
            is_descending: false,
        });
        assert_eq!(*arrange(&table, "", order), [3, 1, 4, 2, 0, 5]);
    }
}
