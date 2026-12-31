//! JSONPath as in RFC 9535.

use std::collections::HashMap;

use kogu_tool::{Control, Problem};
use serde_json::{Map, Number, Value};
use serde_json_path::{JsonPath, PathElement};

use super::problem;
use crate::value::{Kind, Node, Path, Step};

/// The highest number of parentheses inside each other in a query. The parser of the library
/// tries several forms for each level.
const MAX_NESTING: usize = 16;

/// A value that matches a query.
#[derive(Debug)]
pub struct Match<'a> {
    /// The place as a JSONPath.
    pub location: String,
    /// The value.
    pub node: &'a Node,
}

/// Returns the values that match a query in the order of the source.
///
/// # Errors
///
/// Returns a problem with a place in the query if the query is wrong.
pub fn select<'a>(
    root: &'a Node,
    query: &str,
    control: &Control,
) -> Result<Vec<Match<'a>>, Problem> {
    let path = parse(query)?;
    // The library has its own type for a value. The addresses of its values lead back to the
    // nodes, which have all digits of the numbers.
    let value = to_value(root, control)?;
    let mut nodes = HashMap::new();
    connect(&value, root, &mut nodes);
    control.check()?;
    let mut matches = Vec::new();
    for located in path.query_located(&value).iter() {
        control.check()?;
        let steps: Vec<_> = located
            .location()
            .iter()
            .map(|element| match element {
                PathElement::Name(name) => Step::Key(name),
                PathElement::Index(index) => Step::Index(*index),
            })
            .collect();
        if let Some(node) = nodes.get(&address(located.node())) {
            matches.push(Match {
                location: Path(&steps).to_string(),
                node,
            });
        }
    }
    Ok(matches)
}

fn parse(query: &str) -> Result<JsonPath, Problem> {
    let start = query.len() - query.trim_start().len();
    let text = query.trim();
    if !text.starts_with('$') {
        let end = start + text.chars().next().map_or(0, char::len_utf8);
        return Err(problem("A JSONPath starts with $.")
            .hint("Write $ before the first key, such as $.items[0].")
            .at(start..end));
    }
    if let Some(place) = deep_parenthesis(text) {
        return Err(problem(format!(
            "The query has more than {MAX_NESTING} parentheses inside each other."
        ))
        .hint("Remove the parentheses that the filter does not need.")
        .at(start + place..start + place + 1));
    }
    JsonPath::parse(text).map_err(|error| {
        let place = text.floor_char_boundary(error.position());
        let end = text[place..]
            .chars()
            .next()
            .map_or(place, |next| place + next.len_utf8());
        // The end of the query has no sign, so the mark is at the last one.
        let place = if place == end {
            text.floor_char_boundary(place.saturating_sub(1))
        } else {
            place
        };
        problem("The query is not a JSONPath of RFC 9535.")
            .hint("Check the query at the mark. A key with other signs than letters needs ['…'].")
            .at(start + place..start + end)
    })
}

/// Returns the place of the first parenthesis that is too deep. A text in quotes can only
/// make the result too strict for a very unusual query.
fn deep_parenthesis(query: &str) -> Option<usize> {
    let mut level = 0_usize;
    for (place, byte) in query.bytes().enumerate() {
        match byte {
            b'(' | b'[' => level += 1,
            b')' | b']' => level = level.saturating_sub(1),
            _ => {}
        }
        if level > MAX_NESTING {
            return Some(place);
        }
    }
    None
}

fn address(value: &Value) -> usize {
    std::ptr::from_ref(value) as usize
}

fn to_value(node: &Node, control: &Control) -> Result<Value, Problem> {
    Ok(match &node.kind {
        Kind::Null => Value::Null,
        Kind::Bool(value) => Value::Bool(*value),
        // The value decides only the comparisons in a filter.
        Kind::Number(number) => number.parse::<Number>().map_or(Value::Null, Value::Number),
        Kind::NotFinite(number) => Value::from(number.name()),
        Kind::Text(text) | Kind::Date(text) => Value::from(text.as_str()),
        Kind::List(items) => {
            control.check()?;
            let items: Result<_, _> = items.iter().map(|item| to_value(item, control)).collect();
            Value::Array(items?)
        }
        Kind::Map(members) => {
            control.check()?;
            let mut map = Map::with_capacity(members.len());
            for member in members {
                map.insert(member.key.clone(), to_value(&member.value, control)?);
            }
            Value::Object(map)
        }
    })
}

/// Assigns each value of the library to its node.
fn connect<'a>(value: &Value, node: &'a Node, nodes: &mut HashMap<usize, &'a Node>) {
    nodes.insert(address(value), node);
    match (value, &node.kind) {
        (Value::Array(values), Kind::List(items)) => {
            for (value, item) in values.iter().zip(items) {
                connect(value, item, nodes);
            }
        }
        // The keys of a map are unique, so both have the same order.
        (Value::Object(map), Kind::Map(members)) => {
            for (value, member) in map.values().zip(members) {
                connect(value, &member.value, nodes);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;

    /// The bookstore of RFC 9535, section 1.5, without the texts that no test needs.
    const STORE: &str = r#"{"store":{"book":[
        {"category":"reference","author":"Nigel Rees","price":8.95},
        {"category":"fiction","author":"Evelyn Waugh","price":12.99},
        {"category":"fiction","author":"Herman Melville","isbn":"0-553-21311-3","price":8.99},
        {"category":"fiction","author":"J. R. R. Tolkien","isbn":"0-395-19395-8","price":22.99}
        ],"bicycle":{"color":"red","price":399}}}"#;

    fn locations(source: &str, query: &str) -> Vec<String> {
        let control = Control::default();
        let root = json::read(source, &control).unwrap().root;
        let matches = select(&root, query, &control).unwrap();
        matches.into_iter().map(|found| found.location).collect()
    }

    #[test]
    fn the_examples_of_the_specification_have_their_results() {
        // Table 2 of RFC 9535 describes the results.
        let book = |indexes: &[usize], end: &str| -> Vec<String> {
            let books = indexes.iter();
            books.map(|i| format!("$.store.book[{i}]{end}")).collect()
        };
        for (query, expected) in [
            ("$.store.book[*].author", book(&[0, 1, 2, 3], ".author")),
            ("$..author", book(&[0, 1, 2, 3], ".author")),
            ("$..book[2]", book(&[2], "")),
            ("$..book[2].publisher", vec![]),
            ("$..book[-1]", book(&[3], "")),
            ("$..book[:2]", book(&[0, 1], "")),
            ("$..book[?@.isbn]", book(&[2, 3], "")),
            ("$..book[?@.price<10]", book(&[0, 2], "")),
            (
                " $['store']['bicycle'].color ",
                vec!["$.store.bicycle.color".to_owned()],
            ),
        ] {
            assert_eq!(locations(STORE, query), expected, "{query}");
        }
        let expected = ["$.store.book", "$.store.bicycle"];
        assert_eq!(locations(STORE, "$.store.*"), expected);
    }

    #[test]
    fn a_match_keeps_the_digits() {
        let control = Control::default();
        let source = r#"{"b":[12345678901234567890123,1.10],"a":1}"#;
        let root = json::read(source, &control).unwrap().root;
        let matches = select(&root, "$.b[*]", &control).unwrap();
        let numbers: Vec<_> = matches.iter().map(|m| json::preview(m.node)).collect();
        assert_eq!(numbers, ["12345678901234567890123", "1.10"]);
    }

    #[test]
    fn a_wrong_query_has_a_place() {
        let root = Node::from(Kind::Null);
        for (query, place) in [
            ("items", 0..1),
            (" $.a[", 4..5),
            ("$.a b", 3..4),
            ("$['a", 3..4),
            ("", 0..0),
        ] {
            let problem = select(&root, query, &Control::default()).unwrap_err();
            assert_eq!(problem.field, Some("query"), "{query}");
            assert_eq!(problem.place, Some(place), "{query}");
        }
        let query = format!("$[?{}@.a{}]", "(".repeat(40), ")".repeat(40));
        let problem = select(&root, &query, &Control::default()).unwrap_err();
        assert!(problem.message.contains("parentheses"));
        let query = format!("$[?{}@.a==1{}]", "(".repeat(15), ")".repeat(15));
        assert!(select(&root, &query, &Control::default()).is_ok());
    }
}
