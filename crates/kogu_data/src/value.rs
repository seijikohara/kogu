//! The common model of all formats.

use std::{
    collections::{HashMap, HashSet, hash_map::Entry},
    fmt,
    ops::Range,
};

use kogu_tool::{Control, Problem};

/// The highest number of lists and maps inside each other. The functions for a value call
/// themselves for each level, so the limit protects the stack.
pub const MAX_DEPTH: usize = 256;

/// A map with more keys uses a hash set for the search of duplicates.
const LONG_MAP: usize = 16;

/// A value and its place in the source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    /// The value.
    pub kind: Kind,
    /// The bytes of the value in the source. Empty for a calculated value.
    pub span: Range<usize>,
}

/// A value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// No value.
    Null,
    /// A truth value.
    Bool(bool),
    /// A number in the syntax of JSON with all digits of the source.
    Number(String),
    /// A number that JSON does not have.
    NotFinite(NotFinite),
    /// A text.
    Text(String),
    /// A date, a time, or both. Only TOML has a type for the value.
    Date(String),
    /// Values in an order.
    List(Vec<Node>),
    /// Values with keys in the order of the source.
    Map(Vec<Member>),
}

/// A number of YAML and TOML without digits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotFinite {
    /// The positive infinity.
    Infinity,
    /// The negative infinity.
    NegativeInfinity,
    /// Not a number.
    Nan,
}

impl NotFinite {
    /// Returns the name in a format without a syntax for the number.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Infinity => "Infinity",
            Self::NegativeInfinity => "-Infinity",
            Self::Nan => "NaN",
        }
    }
}

/// A key and its value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    /// The key.
    pub key: String,
    /// The bytes of the key in the source.
    pub key_span: Range<usize>,
    /// The value.
    pub value: Node,
}

impl Member {
    /// Creates a member without a place.
    pub fn new(key: impl Into<String>, kind: Kind) -> Self {
        Self {
            key: key.into(),
            key_span: 0..0,
            value: Node::from(kind),
        }
    }
}

impl From<Kind> for Node {
    /// Creates a value without a place.
    fn from(kind: Kind) -> Self {
        Self { kind, span: 0..0 }
    }
}

impl Kind {
    /// Creates a text.
    pub fn text(text: impl Into<String>) -> Self {
        Self::Text(text.into())
    }
}

/// A key that occurs again in the same map.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Duplicate {
    /// The key.
    pub key: String,
    /// The bytes of the later key.
    pub span: Range<usize>,
}

/// Adds the keys that occur again in a map.
pub fn collect_duplicates(members: &[Member], duplicates: &mut Vec<Duplicate>) {
    let mut seen = HashSet::new();
    for (index, member) in members.iter().enumerate() {
        let is_known = if members.len() > LONG_MAP {
            !seen.insert(member.key.as_str())
        } else {
            members[..index]
                .iter()
                .any(|earlier| earlier.key == member.key)
        };
        if is_known {
            duplicates.push(Duplicate {
                key: member.key.clone(),
                span: member.key_span.clone(),
            });
        }
    }
}

/// Keeps the last value of each key. The key stays at its first position.
pub fn keep_last_values(node: &mut Node) {
    match &mut node.kind {
        Kind::List(items) => items.iter_mut().for_each(keep_last_values),
        Kind::Map(members) => {
            let mut duplicates = Vec::new();
            collect_duplicates(members, &mut duplicates);
            if !duplicates.is_empty() {
                let mut kept: Vec<Member> = Vec::with_capacity(members.len());
                let mut positions = HashMap::new();
                for member in members.drain(..) {
                    match positions.entry(member.key.clone()) {
                        Entry::Occupied(position) => kept[*position.get()] = member,
                        Entry::Vacant(position) => {
                            position.insert(kept.len());
                            kept.push(member);
                        }
                    }
                }
                *members = kept;
            }
            for member in members {
                keep_last_values(&mut member.value);
            }
        }
        _ => {}
    }
}

/// Sorts the keys of all maps. Equal keys keep their order.
pub fn sort_keys(node: &mut Node) {
    match &mut node.kind {
        Kind::List(items) => items.iter_mut().for_each(sort_keys),
        Kind::Map(members) => {
            members.sort_by(|a, b| a.key.cmp(&b.key));
            for member in members {
                sort_keys(&mut member.value);
            }
        }
        _ => {}
    }
}

/// How much a value contains.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Size {
    /// The number of keys in all maps.
    pub keys: usize,
    /// The number of values that are not a list or a map.
    pub values: usize,
    /// The number of levels. A single value has no level.
    pub depth: usize,
}

/// Counts the keys, the values, and the levels.
///
/// # Errors
///
/// Returns a problem if the user canceled the tool.
pub fn measure(node: &Node, control: &Control) -> Result<Size, Problem> {
    let mut size = Size::default();
    let mut open = vec![(node, 0)];
    while let Some((node, level)) = open.pop() {
        match &node.kind {
            Kind::List(items) => {
                control.check()?;
                size.depth = size.depth.max(level + 1);
                open.extend(items.iter().map(|item| (item, level + 1)));
            }
            Kind::Map(members) => {
                control.check()?;
                size.depth = size.depth.max(level + 1);
                size.keys += members.len();
                open.extend(members.iter().map(|member| (&member.value, level + 1)));
            }
            _ => size.values += 1,
        }
    }
    Ok(size)
}

/// A step from a value to a value inside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step<'a> {
    /// The value of a key.
    Key(&'a str),
    /// The value at a position. The first position is 0.
    Index(usize),
}

/// The way from the root to a value. The text is a JSONPath.
#[derive(Clone, Copy, Debug)]
pub struct Path<'a>(pub &'a [Step<'a>]);

impl fmt::Display for Path<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("$")?;
        for step in self.0 {
            match step {
                Step::Index(index) => write!(formatter, "[{index}]")?,
                Step::Key(key) if is_short_name(key) => write!(formatter, ".{key}")?,
                Step::Key(key) => {
                    let key = key.replace('\\', "\\\\").replace('\'', "\\'");
                    write!(formatter, "['{key}']")?;
                }
            }
        }
        Ok(())
    }
}

/// Returns whether JSONPath accepts a key after a dot.
fn is_short_name(key: &str) -> bool {
    let is_start = |c: char| c.is_ascii_alphabetic() || c == '_' || !c.is_ascii();
    key.starts_with(is_start) && key.chars().all(|c| is_start(c) || c.is_ascii_digit())
}

/// The starts of the lines of a source, for the lines of many places.
#[derive(Debug)]
pub struct Lines(Vec<usize>);

impl Lines {
    /// Finds the lines of a source.
    pub fn new(source: &str) -> Self {
        let breaks = source
            .bytes()
            .enumerate()
            .filter(|(_, byte)| *byte == b'\n');
        Self(breaks.map(|(position, _)| position).collect())
    }

    /// Returns the number of the line at a byte. The first line is 1.
    pub fn at(&self, byte: usize) -> usize {
        1 + self.0.partition_point(|position| *position < byte)
    }
}

/// Returns the number of the line at a byte. The first line is 1.
pub fn line_at(source: &str, byte: usize) -> usize {
    let end = byte.min(source.len());
    1 + source.as_bytes()[..end]
        .iter()
        .filter(|byte| **byte == b'\n')
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(text: &str) -> Kind {
        Kind::Number(text.to_owned())
    }

    #[test]
    fn a_path_is_a_json_path() {
        let steps = [
            Step::Key("items"),
            Step::Index(3),
            Step::Key("first name"),
            Step::Key("it's"),
            Step::Key("名前"),
            Step::Key("1st"),
            Step::Key(""),
        ];
        assert_eq!(
            Path(&steps).to_string(),
            "$.items[3]['first name']['it\\'s'].名前['1st']['']"
        );
        assert_eq!(Path(&[]).to_string(), "$");
    }

    #[test]
    fn the_last_value_of_a_key_stays() {
        for length in [2, 40] {
            let mut members: Vec<_> = (0..length)
                .map(|index| Member::new(index.to_string(), Kind::Null))
                .collect();
            members.push(Member::new("0", number("1")));
            let mut duplicates = Vec::new();
            collect_duplicates(&members, &mut duplicates);
            assert_eq!(duplicates.len(), 1);
            assert_eq!(duplicates[0].key, "0");
            let mut node = Node::from(Kind::Map(members));
            keep_last_values(&mut node);
            let Kind::Map(members) = node.kind else {
                panic!("the value is no map");
            };
            assert_eq!(members.len(), length);
            assert_eq!(members[0], Member::new("0", number("1")));
        }
    }

    #[test]
    fn the_size_counts_keys_values_and_levels() {
        let list = Kind::List(vec![Kind::Null.into(), number("1").into()]);
        let map = Kind::Map(vec![
            Member::new("a", list),
            Member::new("b", Kind::text("c")),
        ]);
        let size = measure(&map.into(), &Control::default()).unwrap();
        let expected = Size {
            keys: 2,
            values: 3,
            depth: 2,
        };
        assert_eq!(size, expected);
    }

    #[test]
    fn a_line_starts_after_a_line_feed() {
        assert_eq!(line_at("a\r\nb\n", 0), 1);
        assert_eq!(line_at("a\r\nb\n", 3), 2);
        assert_eq!(line_at("a\r\nb\n", 99), 3);
        let source = "a\r\nb\n\nc";
        let lines = Lines::new(source);
        for byte in 0..=source.len() {
            assert_eq!(lines.at(byte), line_at(source, byte), "{byte}");
        }
    }
}
