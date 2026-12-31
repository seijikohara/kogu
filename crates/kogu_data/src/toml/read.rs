//! Reads TOML.

use std::ops::Range;

use kogu_tool::{Control, Problem};
use toml_edit::{Array, Document, Item, Key, TableLike, TomlError, Value};

use crate::{
    value::{Kind, Member, Node, NotFinite},
    yaml::{decimal, whole},
};

/// The errors that need other words. Each row has a part of the text of the parser, whether
/// the rest of the line must be empty, the message, and the hint.
const KNOWN_ERRORS: &[(&str, bool, &str, &str)] = &[
    (
        "string values must be quoted",
        true,
        "The key has no value.",
        "Add a value after the equals sign.",
    ),
    (
        "string values must be quoted",
        false,
        "TOML does not know this value.",
        "Put a text into double quotes.",
    ),
    (
        "unclosed array",
        false,
        "The list has no end.",
        "Add ] at the end of the list.",
    ),
    (
        "unclosed table",
        false,
        "The header has no end.",
        "Add ] at the end of the header.",
    ),
    (
        "unclosed inline table",
        false,
        "The table in braces has no end.",
        "Add } at the end of the table.",
    ),
    (
        "invalid unquoted key",
        false,
        "The key has a character that needs quotes.",
        "Put the key into double quotes.",
    ),
    (
        "key with no value",
        false,
        "The line has no equals sign.",
        "Write a key, an equals sign, and a value.",
    ),
    (
        "unexpected key or value",
        false,
        "The line continues after the value.",
        "Start each entry on its own line.",
    ),
    (
        "cannot recurse further",
        false,
        "The TOML has more than 80 levels.",
        "Use a part of the content.",
    ),
];

/// Reads the values of a TOML text.
///
/// # Errors
///
/// Returns a problem with the place of the first error.
pub fn read(source: &str, control: &Control) -> Result<Node, Problem> {
    let document = Document::parse(source).map_err(|error| problem(&error, source))?;
    Reader { source, control }.table(document.as_table(), 0..source.len())
}

/// Explains an error of the parser.
pub fn problem(error: &TomlError, source: &str) -> Problem {
    let place = error.span().unwrap_or(source.len()..source.len());
    let place = if source.get(place.clone()).is_some() {
        place
    } else {
        source.len()..source.len()
    };
    let message = error.message();
    if message.contains("duplicate key") {
        let text = format!(
            "The key {} occurs twice in the same table.",
            &source[place.clone()]
        );
        return Problem::new(text)
            .hint("Rename or remove one of the keys.")
            .at(place);
    }
    // The end of the line has no value.
    let is_missing = source[place.start..].trim_start_matches([' ', '\t']);
    let is_missing = is_missing.is_empty() || is_missing.starts_with(['\n', '\r', '#']);
    let known = KNOWN_ERRORS
        .iter()
        .find(|(part, needs_missing, ..)| message.contains(part) && (!needs_missing || is_missing));
    let (text, hint) = match known {
        Some((_, _, text, hint)) => ((*text).to_owned(), *hint),
        None => {
            let message = message.lines().next().unwrap_or_default();
            (
                format!("The TOML is not valid here: {message}."),
                "Check the line. Each entry needs a key, an equals sign, and a value.",
            )
        }
    };
    Problem::new(text).hint(hint).at(place)
}

struct Reader<'a> {
    source: &'a str,
    control: &'a Control,
}

impl Reader<'_> {
    fn table(&self, table: &dyn TableLike, span: Range<usize>) -> Result<Node, Problem> {
        self.control.check()?;
        let mut members = Vec::with_capacity(table.len());
        for (name, item) in table.iter() {
            let value = match item {
                Item::None => continue,
                Item::Value(value) => self.value(value)?,
                Item::Table(table) => {
                    let span = table.span().unwrap_or_default();
                    self.table(table, span)?
                }
                Item::ArrayOfTables(tables) => {
                    let items = tables
                        .iter()
                        .map(|table| self.table(table, table.span().unwrap_or_default()))
                        .collect::<Result<_, _>>()?;
                    Node {
                        kind: Kind::List(items),
                        span: tables.span().unwrap_or_default(),
                    }
                }
            };
            members.push(Member {
                key: name.to_owned(),
                key_span: table.key(name).and_then(Key::span).unwrap_or_default(),
                value,
            });
        }
        Ok(Node {
            kind: Kind::Map(members),
            span,
        })
    }

    fn list(&self, array: &Array) -> Result<Kind, Problem> {
        self.control.check()?;
        let items = array.iter().map(|value| self.value(value));
        Ok(Kind::List(items.collect::<Result<_, _>>()?))
    }

    fn value(&self, value: &Value) -> Result<Node, Problem> {
        let span = value.span().unwrap_or_default();
        let literal = self.source.get(span.clone()).unwrap_or_default();
        let kind = match value {
            Value::String(text) => Kind::text(text.value()),
            Value::Boolean(value) => Kind::Bool(*value.value()),
            Value::Datetime(_) => Kind::text(literal),
            Value::Integer(number) => number_kind(literal, || number.value().to_string()),
            Value::Float(number) => number_kind(literal, || number.value().to_string()),
            Value::Array(array) => self.list(array)?,
            Value::InlineTable(table) => return self.table(table, span),
        };
        let kind = match (value, kind) {
            (Value::Datetime(_), Kind::Text(text)) => Kind::Date(text),
            (_, kind) => kind,
        };
        Ok(Node { kind, span })
    }
}

/// Returns a number with its digits from the source.
fn number_kind(literal: &str, value: impl Fn() -> String) -> Kind {
    let text = literal.replace('_', "");
    let special = match text.trim_start_matches('+') {
        "inf" => Some(NotFinite::Infinity),
        "-inf" => Some(NotFinite::NegativeInfinity),
        "nan" | "-nan" => Some(NotFinite::Nan),
        _ => None,
    };
    if let Some(number) = special {
        return Kind::NotFinite(number);
    }
    let base = [("0x", 16), ("0o", 8), ("0b", 2)]
        .into_iter()
        .find_map(|(prefix, base)| Some((text.strip_prefix(prefix)?, base)));
    let number = match base {
        Some((digits, base)) => whole(digits, base),
        None => decimal(&text),
    };
    Kind::Number(number.unwrap_or_else(value))
}
