//! Reads rows from JSON and JSON Lines.

use std::{collections::HashMap, fmt};

use kogu_tool::{Problem, format};
use serde::{
    Deserialize, Deserializer,
    de::{MapAccess, Visitor},
};
use serde_json::value::RawValue;

use super::{CELL_LIMIT, COLUMN_LIMIT, too_many_columns, too_many_values};
use crate::grid::{Cell, Grid};

/// The name of the column for values that are no objects.
const VALUE_COLUMN: &str = "value";

/// The rows of a JSON text.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Rows {
    /// Objects, or single values. The keys are the names of the columns.
    Named(Grid, Duplicates),
    /// Arrays without names. The first one can contain the names.
    Arrays(Vec<Vec<Cell>>),
}

/// The keys that occur again in the same object. The row has only the last value.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Duplicates {
    count: usize,
    /// The first key and its line.
    first: Option<(String, usize)>,
}

impl Duplicates {
    fn add(&mut self, key: &str, value: &RawValue, text: &str) {
        self.count += 1;
        self.first.get_or_insert_with(|| {
            // The value is a part of the text.
            let start = value.get().as_ptr().addr() - text.as_ptr().addr();
            let before = text.as_bytes().iter().take(start);
            let line = 1 + before.filter(|byte| **byte == b'\n').count();
            (key.to_owned(), line)
        });
    }

    /// Returns a sentence about the keys.
    pub fn caution(&self) -> Option<String> {
        let (key, line) = self.first.as_ref()?;
        let line = format::number(*line as u64);
        let what = if self.count == 1 {
            format!("The key {key} occurs again in the same object on line {line}.")
        } else {
            let keys = format::count(self.count, "key");
            format!("{keys} occur again in the same object. The first one is {key} on line {line}.")
        };
        Some(what + " The result uses the last value.")
    }
}

/// Reports whether the text starts as an array or as an object in JSON. The start of a
/// text in brackets, such as `[a],b`, is no JSON.
pub(crate) fn is_json(text: &str) -> bool {
    let text = text.trim_start();
    let next = |rest: &str| rest.trim_start().chars().next();
    if let Some(rest) = text.strip_prefix('{') {
        matches!(next(rest), Some('"' | '}'))
    } else if let Some(rest) = text.strip_prefix('[') {
        matches!(next(rest), Some('{' | '[' | ']' | '"' | '-' | '0'..='9'))
            || ["true", "false", "null"]
                .iter()
                .any(|word| rest.trim_start().starts_with(word))
    } else {
        false
    }
}

/// Reads an array, one object, or JSON Lines.
///
/// # Errors
///
/// Returns a problem with the position if the text is not valid, or if its items have no
/// common form.
pub(crate) fn read(text: &str) -> Result<Rows, Problem> {
    let mut items: Vec<&RawValue> = Vec::new();
    for value in serde_json::Deserializer::from_str(text).into_iter::<&RawValue>() {
        items.push(value.map_err(|error| wrong_syntax(text, &error))?);
    }
    if let [only] = items[..]
        && only.get().starts_with('[')
    {
        items = serde_json::from_str(only.get()).map_err(|error| wrong_syntax(text, &error))?;
    }
    if items.is_empty() {
        return Err(Problem::new("The JSON array is empty.").hint("Paste an array with items."));
    }
    let count = |start| {
        items
            .iter()
            .filter(|item| item.get().starts_with(start))
            .count()
    };
    let (objects, arrays) = (count('{'), count('['));
    if objects == items.len() {
        read_objects(&items, text)
    } else if arrays == items.len() {
        read_arrays(&items).map(Rows::Arrays)
    } else if objects == 0 && arrays == 0 {
        let grid = Grid {
            names: vec![VALUE_COLUMN.to_owned()],
            rows: items.iter().map(|item| vec![cell(item)]).collect(),
        };
        Ok(Rows::Named(grid, Duplicates::default()))
    } else {
        let start = if objects > arrays { '{' } else { '[' };
        let form = if start == '{' {
            "an object"
        } else {
            "an array"
        };
        let other = items.iter().position(|item| !item.get().starts_with(start));
        let number = format::number(other.unwrap_or_default() as u64 + 1);
        Err(
            Problem::new(format!("Item {number} of the JSON text is not {form}."))
                .hint("Use the same form for all items."),
        )
    }
}

/// Reads the objects. The items are parts of the text.
fn read_objects(items: &[&RawValue], text: &str) -> Result<Rows, Problem> {
    let mut grid = Grid::default();
    let mut columns: HashMap<String, usize> = HashMap::new();
    let mut duplicates = Duplicates::default();
    // The number of the last item with the key of each column.
    let mut last_items = Vec::new();
    let mut values = 0;
    for (item, number) in items.iter().zip(1..) {
        let members: Members = serde_json::from_str(item.get()).map_err(|_| unreadable())?;
        let mut row = vec![Cell::Missing; grid.names.len()];
        for (key, value) in members.0 {
            let index = if let Some(index) = columns.get(&key) {
                *index
            } else {
                grid.names.push(key.clone());
                last_items.push(0);
                columns.insert(key, grid.names.len() - 1);
                grid.names.len() - 1
            };
            if std::mem::replace(&mut last_items[index], number) == number {
                duplicates.add(&grid.names[index], value, text);
            }
            if index >= COLUMN_LIMIT {
                return Err(too_many_columns(grid.names.len()));
            }
            if row.len() <= index {
                row.resize(index + 1, Cell::Missing);
            }
            row[index] = cell(value);
        }
        values += row.len();
        if values > CELL_LIMIT {
            return Err(too_many_values());
        }
        grid.rows.push(row);
    }
    if grid.names.is_empty() {
        return Err(Problem::new("The JSON text contains no object with a key.")
            .hint("Use an array of objects, such as [{\"name\": \"Ada\"}]."));
    }
    if grid.names.len().saturating_mul(grid.rows.len()) > CELL_LIMIT {
        return Err(too_many_values());
    }
    for row in &mut grid.rows {
        row.resize(grid.names.len(), Cell::Missing);
    }
    Ok(Rows::Named(grid, duplicates))
}

fn read_arrays(items: &[&RawValue]) -> Result<Vec<Vec<Cell>>, Problem> {
    let mut rows = Vec::with_capacity(items.len());
    let mut values = 0;
    for item in items {
        let row: Vec<&RawValue> = serde_json::from_str(item.get()).map_err(|_| unreadable())?;
        values += row.len();
        if values > CELL_LIMIT {
            return Err(too_many_values());
        }
        rows.push(row.into_iter().map(cell).collect());
    }
    Ok(rows)
}

/// The keys and the values of an object in their order.
struct Members<'a>(Vec<(String, &'a RawValue)>);

impl<'de> Deserialize<'de> for Members<'de> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Keys;

        impl<'de> Visitor<'de> for Keys {
            type Value = Members<'de>;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("an object")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut members = Vec::new();
                while let Some(member) = map.next_entry()? {
                    members.push(member);
                }
                Ok(Members(members))
            }
        }

        deserializer.deserialize_map(Keys)
    }
}

fn cell(value: &RawValue) -> Cell {
    let raw = value.get();
    match raw.as_bytes().first() {
        Some(b'n') => Cell::Missing,
        Some(b't') => Cell::Boolean(true),
        Some(b'f') => Cell::Boolean(false),
        // A half of a surrogate pair is valid in JSON, but it is no text.
        Some(b'"') => serde_json::from_str(raw).map_or_else(|_| Cell::text(raw), Cell::Text),
        Some(b'{' | b'[') => Cell::Json(compact(raw)),
        _ => Cell::text_or_number(raw),
    }
}

impl Cell {
    fn text_or_number(raw: &str) -> Self {
        if crate::grid::is_number(raw) {
            Self::number(raw)
        } else {
            Self::text(raw)
        }
    }
}

/// Removes the white space between the tokens of a valid JSON text.
fn compact(raw: &str) -> String {
    let mut result = String::with_capacity(raw.len());
    let (mut is_string, mut is_escaped) = (false, false);
    for character in raw.chars() {
        if is_string {
            is_string = is_escaped || character != '"';
            is_escaped = !is_escaped && character == '\\';
        } else if character.is_ascii_whitespace() {
            continue;
        } else {
            is_string = character == '"';
        }
        result.push(character);
    }
    result
}

fn unreadable() -> Problem {
    Problem::new("The JSON text contains a key that is no valid Unicode text.")
        .hint("Correct the escapes that start with \\u.")
}

/// Describes an error of the parser with its position in the text.
fn wrong_syntax(text: &str, error: &serde_json::Error) -> Problem {
    if error.is_eof() {
        return Problem::new("The JSON text ends before its last bracket.")
            .hint("Add the missing part.")
            .at(text.trim_end().len()..text.len());
    }
    let mut start = 0;
    for _ in 1..error.line() {
        start += text[start..].find('\n').map_or(0, |end| end + 1);
    }
    // The column counts bytes from 1.
    let start = (start + error.column().saturating_sub(1)).min(text.len());
    let start = text.floor_char_boundary(start);
    let length = text[start..].chars().next().map_or(0, char::len_utf8);
    let message = error.to_string();
    let reason = message.split(" at line ").next().unwrap_or_default();
    Problem::new(format!("The JSON text has a wrong character: {reason}."))
        .hint("Correct the text, or select a separator if the text is no JSON.")
        .at(start..start + length)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(text: &str) -> Grid {
        match read(text).unwrap() {
            Rows::Named(grid, _) => grid,
            Rows::Arrays(rows) => panic!("{rows:?}"),
        }
    }

    #[test]
    fn objects_give_columns_in_the_order_of_their_keys() {
        let text =
            r#"[{"b": 1.50, "a": "x\né"}, {"c": [1, {"d": " \" "}], "b": null}, {"a": true}]"#;
        let grid = named(text);
        assert_eq!(grid.names, ["b", "a", "c"]);
        let expected = [
            vec![Cell::number("1.50"), Cell::text("x\né"), Cell::Missing],
            vec![
                Cell::Missing,
                Cell::Missing,
                Cell::Json(r#"[1,{"d":" \" "}]"#.to_owned()),
            ],
            vec![Cell::Missing, Cell::Boolean(true), Cell::Missing],
        ];
        assert_eq!(grid.rows, expected);
    }

    #[test]
    fn json_lines_and_one_object_give_rows() {
        assert_eq!(named("{\"a\":1}\n{\"a\":2}\n").rows.len(), 2);
        assert_eq!(named("{\"a\":1}").rows.len(), 1);
        assert_eq!(named("[1, \"x\"]").names, ["value"]);
        let arrays = read("[[\"a\"], [12345678901234567890]]").unwrap();
        let expected = vec![
            vec![Cell::text("a")],
            vec![Cell::number("12345678901234567890")],
        ];
        assert_eq!(arrays, Rows::Arrays(expected));
        assert_eq!(read("[1]\n[2]").unwrap(), read("[[1],[2]]").unwrap());
    }

    #[test]
    fn a_wrong_text_has_a_position() {
        let place = |text: &str| read(text).unwrap_err().place;
        assert_eq!(place("[{\"a\": 1}\n é]"), Some(11..13));
        assert_eq!(place("[{\"a\": 1 "), Some(8..9));
        let problem = read("[1, {}]").unwrap_err();
        assert_eq!(problem.message, "Item 1 of the JSON text is not an object.");
        assert_eq!(
            read("[{\"a\": 1}, 2]").unwrap_err().message,
            "Item 2 of the JSON text is not an object."
        );
        assert_eq!(read("[ ]").unwrap_err().message, "The JSON array is empty.");
        assert!(read("[{}]").is_err());
        assert!(read(&"[".repeat(100_000)).is_err());
        assert!(read("[{\"\\ud800\": 1}]").is_err());
        assert_eq!(named("[\"\\ud800\"]").rows[0], [Cell::text("\"\\ud800\"")]);
    }

    #[test]
    fn too_many_columns_are_a_problem() {
        let objects: Vec<_> = (0..=COLUMN_LIMIT)
            .map(|index| format!("{{\"{index}\":1}}"))
            .collect();
        assert!(read(&objects.join("\n")).is_err());
        assert!(read(&objects[1..].join("\n")).is_ok());
    }

    #[test]
    fn only_the_start_of_an_array_or_an_object_is_json() {
        for text in ["[]", " [{", "{\"a", "{}", "[ -1", "[true]", "[null,"] {
            assert!(is_json(text), "{text}");
        }
        for text in ["", "[a],b", "{a}", "[", "a,b", "[x]\n"] {
            assert!(!is_json(text), "{text}");
        }
    }
}
