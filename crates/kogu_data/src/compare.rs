//! Finds the differences between two values.

use std::collections::HashMap;

use kogu_tool::{Control, Problem};

use crate::{
    json,
    value::{Kind, Member, Node, Path, Step},
};

/// The highest number of differences with a place. The window shows more only slowly.
pub const MAX_DIFFERENCES: usize = 100_000;

/// What happened to a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// Both sides have different values.
    Changed,
    /// Only the right side has the value.
    Added,
    /// Only the left side has the value.
    Removed,
}

/// A place with different values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Difference {
    /// The place as a JSONPath, or as an XPath for two XML texts. A place in a list has the position of the left side.
    pub location: String,
    /// The start of the left value.
    pub left: String,
    /// The start of the right value.
    pub right: String,
    /// The type of the difference.
    pub change: Change,
}

/// The differences between two values.
#[derive(Debug, Default)]
pub struct Differences {
    /// The first differences up to [`MAX_DIFFERENCES`].
    pub items: Vec<Difference>,
    /// The numbers of changed, added, and removed values.
    pub counts: [usize; 3],
}

impl Differences {
    /// Adds a difference with its place and with the starts of both values. After
    /// [`MAX_DIFFERENCES`], only its number counts.
    pub fn add(&mut self, change: Change, describe: impl FnOnce() -> [String; 3]) {
        self.counts[change as usize] += 1;
        if self.items.len() < MAX_DIFFERENCES {
            let [location, left, right] = describe();
            self.items.push(Difference {
                location,
                left,
                right,
                change,
            });
        }
    }
}

/// Compares two values. The order of the keys has no effect.
///
/// XML has no types, no null, and no list with one entry. If `ignores_types` is true, the
/// function compares such values by their text.
///
/// # Errors
///
/// Returns a problem if the user canceled the tool.
pub fn compare(
    left: &Node,
    right: &Node,
    ignores_types: bool,
    control: &Control,
) -> Result<Differences, Problem> {
    let mut comparison = Comparison {
        ignores_types,
        control,
        path: Vec::new(),
        result: Differences::default(),
    };
    comparison.nodes(left, right)?;
    Ok(comparison.result)
}

struct Comparison<'a> {
    ignores_types: bool,
    control: &'a Control,
    path: Vec<Step<'a>>,
    result: Differences,
}

impl<'a> Comparison<'a> {
    fn nodes(&mut self, left: &'a Node, right: &'a Node) -> Result<(), Problem> {
        match (&left.kind, &right.kind) {
            (Kind::Map(left), Kind::Map(right)) => self.maps(left, right),
            (Kind::List(left), Kind::List(right)) => self.lists(left, right),
            (Kind::List(items), _) if self.ignores_types => {
                self.lists(items, std::slice::from_ref(right))
            }
            (_, Kind::List(items)) if self.ignores_types => {
                self.lists(std::slice::from_ref(left), items)
            }
            _ => {
                if !self.is_equal(left, right)? {
                    self.add(Change::Changed, Some(left), Some(right));
                }
                Ok(())
            }
        }
    }

    fn maps(&mut self, left: &'a [Member], right: &'a [Member]) -> Result<(), Problem> {
        self.control.check()?;
        let index = |members: &'a [Member]| -> HashMap<&'a str, &'a Node> {
            let members = members.iter();
            members
                .map(|member| (member.key.as_str(), &member.value))
                .collect()
        };
        let right_values = index(right);
        for member in left {
            self.path.push(Step::Key(&member.key));
            match right_values.get(member.key.as_str()) {
                Some(value) => self.nodes(&member.value, value)?,
                None => self.add(Change::Removed, Some(&member.value), None),
            }
            self.path.pop();
        }
        let left_values = index(left);
        for member in right {
            if !left_values.contains_key(member.key.as_str()) {
                self.path.push(Step::Key(&member.key));
                self.add(Change::Added, None, Some(&member.value));
                self.path.pop();
            }
        }
        Ok(())
    }

    /// Compares two lists. The equal entries at both ends do not count, so one new entry
    /// between others is one difference.
    fn lists(&mut self, left: &'a [Node], right: &'a [Node]) -> Result<(), Problem> {
        self.control.check()?;
        let shorter = left.len().min(right.len());
        let mut start = 0;
        while start < shorter && self.is_equal(&left[start], &right[start])? {
            start += 1;
        }
        let mut end = 0;
        while end < shorter - start
            && self.is_equal(&left[left.len() - 1 - end], &right[right.len() - 1 - end])?
        {
            end += 1;
        }
        let left = &left[start..left.len() - end];
        let right = &right[start..right.len() - end];
        for index in 0..left.len().max(right.len()) {
            self.path.push(Step::Index(start + index));
            match (left.get(index), right.get(index)) {
                (Some(left), Some(right)) => self.nodes(left, right)?,
                (Some(left), None) => self.add(Change::Removed, Some(left), None),
                (None, right) => self.add(Change::Added, None, right),
            }
            self.path.pop();
        }
        Ok(())
    }

    fn add(&mut self, change: Change, left: Option<&Node>, right: Option<&Node>) {
        self.result.add(change, || {
            let preview = |node: Option<&Node>| node.map(json::preview).unwrap_or_default();
            let location = Path(&self.path).to_string();
            [location, preview(left), preview(right)]
        });
    }

    fn is_equal(&self, left: &Node, right: &Node) -> Result<bool, Problem> {
        Ok(match (&left.kind, &right.kind) {
            (Kind::Map(left), Kind::Map(right)) => {
                self.control.check()?;
                left.len() == right.len() && self.are_members_equal(left, right)?
            }
            (Kind::List(left), Kind::List(right)) => {
                self.control.check()?;
                left.len() == right.len() && self.are_items_equal(left, right)?
            }
            (Kind::List(items), other) | (other, Kind::List(items)) => {
                self.ignores_types
                    && !matches!(other, Kind::List(_))
                    && items.len() == 1
                    && if matches!(left.kind, Kind::List(_)) {
                        self.is_equal(&items[0], right)?
                    } else {
                        self.is_equal(left, &items[0])?
                    }
            }
            (Kind::Map(members), other) | (other, Kind::Map(members)) => {
                self.ignores_types && members.is_empty() && plain_text(other) == Some("")
            }
            (left, right) => {
                is_same_scalar(left, right) || (self.ignores_types && is_same_text(left, right))
            }
        })
    }

    fn are_items_equal(&self, left: &[Node], right: &[Node]) -> Result<bool, Problem> {
        for (left, right) in left.iter().zip(right) {
            if !self.is_equal(left, right)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn are_members_equal(&self, left: &[Member], right: &[Member]) -> Result<bool, Problem> {
        // Most maps have the same order on both sides, and need no index.
        let has_same_order = left.iter().zip(right).all(|(a, b)| a.key == b.key);
        let values: HashMap<_, _> = if has_same_order {
            HashMap::new()
        } else {
            let members = right.iter();
            members
                .map(|member| (member.key.as_str(), &member.value))
                .collect()
        };
        for (index, member) in left.iter().enumerate() {
            let other = if has_same_order {
                Some(&right[index].value)
            } else {
                values.get(member.key.as_str()).copied()
            };
            match other {
                Some(other) if self.is_equal(&member.value, other)? => {}
                _ => return Ok(false),
            }
        }
        Ok(true)
    }
}

/// Compares two single values. Only TOML has a type for a date, so a date is equal to its
/// text.
fn is_same_scalar(left: &Kind, right: &Kind) -> bool {
    match (left, right) {
        (Kind::Number(left), Kind::Number(right)) => is_same_number(left, right),
        (Kind::Text(left) | Kind::Date(left), Kind::Text(right) | Kind::Date(right)) => {
            left == right
        }
        (left, right) => left == right,
    }
}

/// Compares two values by their texts.
fn is_same_text(left: &Kind, right: &Kind) -> bool {
    let (Some(left), Some(right)) = (plain_text(left), plain_text(right)) else {
        return false;
    };
    left == right
        || (json::is_number(left) && json::is_number(right) && is_same_number(left, right))
}

/// Returns the text of a single value in XML.
fn plain_text(kind: &Kind) -> Option<&str> {
    Some(match kind {
        Kind::Null => "",
        Kind::Bool(true) => "true",
        Kind::Bool(false) => "false",
        Kind::Number(text) | Kind::Text(text) | Kind::Date(text) => text,
        Kind::NotFinite(number) => number.name(),
        Kind::List(_) | Kind::Map(_) => return None,
    })
}

/// Compares two numbers with all digits. The numbers `1`, `1.0`, and `10e-1` are equal.
fn is_same_number(left: &str, right: &str) -> bool {
    if left == right {
        return true;
    }
    match (parts(left), parts(right)) {
        (Some(left), Some(right)) => left == right,
        _ => false,
    }
}

/// Returns the sign, the digits without zeros at both ends, and the exponent of the last
/// digit. `None` means that the exponent is too large.
fn parts(number: &str) -> Option<(bool, String, i64)> {
    let (number, exponent) = match number.split_once(['e', 'E']) {
        Some((number, exponent)) => (number, exponent.parse::<i64>().ok()?),
        None => (number, 0),
    };
    let (is_negative, number) = match number.strip_prefix('-') {
        Some(number) => (true, number),
        None => (false, number),
    };
    let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
    let digits = format!("{whole}{fraction}");
    let digits = digits.trim_start_matches('0');
    let significant = digits.trim_end_matches('0');
    if significant.is_empty() {
        return Some((false, String::new(), 0));
    }
    let zeros = i64::try_from(digits.len() - significant.len()).ok()?;
    let places = i64::try_from(fraction.len()).ok()?;
    let exponent = exponent.checked_add(zeros)?.checked_sub(places)?;
    Some((is_negative, significant.to_owned(), exponent))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn differences(left: &str, right: &str, ignores_types: bool) -> Vec<String> {
        let control = Control::default();
        let read = |source| json::read(source, &control).unwrap().root;
        let result = compare(&read(left), &read(right), ignores_types, &control).unwrap();
        assert_eq!(result.items.len(), result.counts.iter().sum::<usize>());
        let items = result.items.into_iter();
        items
            .map(|item| {
                format!(
                    "{:?} {} {}|{}",
                    item.change, item.location, item.left, item.right
                )
            })
            .collect()
    }

    #[test]
    fn the_order_of_the_keys_has_no_effect() {
        let left = r#"{"a":[{"b":1,"c":2}],"d":null}"#;
        let right = r#"{"d":null,"a":[{"c":2,"b":1}]}"#;
        assert_eq!(differences(left, right, false), Vec::<String>::new());
    }

    #[test]
    fn each_difference_has_a_place_and_a_type() {
        let left = r#"{"a":1,"b":{"c":"x"},"d":[1,2],"e":1}"#;
        let right = r#"{"a":"1","b":{"c":"y","f":{}},"d":[1,2,3]}"#;
        let expected = [
            "Changed $.a 1|\"1\"",
            "Changed $.b.c \"x\"|\"y\"",
            "Added $.b.f |{}",
            "Added $.d[2] |3",
            "Removed $.e 1|",
        ];
        assert_eq!(differences(left, right, false), expected);
        assert_eq!(
            differences("[1]", "{}", false),
            ["Changed $ [1]|{}".to_owned()]
        );
    }

    #[test]
    fn a_new_entry_between_others_is_one_difference() {
        let expected = ["Added $[1] |9"];
        assert_eq!(differences("[1,2,3]", "[1,9,2,3]", false), expected);
        let expected = ["Removed $[0] 1|"];
        assert_eq!(differences("[1,1]", "[1]", false).len(), 1);
        assert_eq!(differences("[1,2]", "[2]", false), expected);
        let left = r#"[{"id":1,"n":"a"},{"id":2,"n":"b"}]"#;
        let right = r#"[{"id":1,"n":"a"},{"id":2,"n":"c"}]"#;
        assert_eq!(
            differences(left, right, false),
            ["Changed $[1].n \"b\"|\"c\""]
        );
    }

    #[test]
    fn two_forms_of_a_number_are_equal() {
        for (left, right) in [
            ("1", "1.0"),
            ("1", "10e-1"),
            ("0", "-0.00"),
            ("1200", "1.2E+3"),
            ("0.001", "1e-3"),
        ] {
            assert!(is_same_number(left, right), "{left} {right}");
        }
        for (left, right) in [
            ("1", "-1"),
            ("12345678901234567890", "12345678901234567891"),
            ("0.1", "0.10000000000000000001"),
            ("1e99999999999999999999", "1e99999999999999999998"),
        ] {
            assert!(!is_same_number(left, right), "{left} {right}");
        }
    }

    #[test]
    fn values_without_types_have_equal_texts() {
        let left = r#"{"a":{"b":"1.0","c":"true","d":"","e":"x"}}"#;
        let right = r#"{"a":{"b":[1],"c":true,"d":null,"e":["x","y"]}}"#;
        let expected = ["Added $.a.e[1] |\"y\""];
        assert_eq!(differences(left, right, true), expected);
        assert_eq!(differences(left, right, false).len(), 4);
    }
}
