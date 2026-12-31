//! JSON without a change of its values.
//!
//! A parser changes long numbers and the order of the names. The functions keep both,
//! because the signature belongs to the exact text.

use std::{collections::BTreeSet, fmt};

use kogu_tool::{Problem, place};
use serde::{
    Deserialize, Deserializer,
    de::{MapAccess, Visitor},
};
use serde_json::value::RawValue;

/// The longest text in the window, in bytes. The indentation of nested lists can be much
/// longer than their content.
const TEXT_LIMIT: usize = 20_000_000;
const INDENT: &str = "  ";

/// Adds line breaks and an indentation to a correct JSON text. A text that would be too
/// long stays unchanged.
pub fn pretty(json: &str) -> String {
    let mut text = String::with_capacity(json.len() * 2);
    let mut level = 0_usize;
    let mut in_string = false;
    let mut is_escaped = false;
    // The start of a list or of an object without a value.
    let mut is_open = false;
    let line = |text: &mut String, level: usize| {
        text.push('\n');
        (0..level).for_each(|_| text.push_str(INDENT));
    };
    for character in json.chars() {
        if text.len() > TEXT_LIMIT {
            return json.to_owned();
        }
        if in_string {
            text.push(character);
            in_string = is_escaped || character != '"';
            is_escaped = !is_escaped && character == '\\';
            continue;
        }
        if character.is_ascii_whitespace() {
            continue;
        }
        let is_end = matches!(character, ']' | '}');
        if is_end {
            level = level.saturating_sub(1);
        }
        if is_open != is_end {
            line(&mut text, level);
        }
        is_open = false;
        text.push(character);
        match character {
            '"' => in_string = true,
            '[' | '{' => {
                level += 1;
                is_open = true;
            }
            ',' => line(&mut text, level),
            ':' => text.push(' '),
            _ => {}
        }
    }
    text
}

/// The claims of a new token. Each value is the original JSON text.
#[derive(Debug)]
pub struct Claims<'a>(Vec<(String, &'a str)>);

impl<'a> Claims<'a> {
    /// Reads a JSON object.
    ///
    /// # Errors
    ///
    /// Returns a problem if the text is not an object, or if a name occurs twice.
    pub fn read(text: &'a str) -> Result<Self, Problem> {
        let claims: Self = serde_json::from_str(text).map_err(|error| {
            let first = text.trim_start().chars().next();
            if first != Some('{') {
                return Problem::new("The claims are not a JSON object.")
                    .hint("Start the claims with { and end them with }.")
                    .in_field("source");
            }
            let line = text.split_inclusive('\n').take(error.line().max(1) - 1);
            let start: usize = line.map(str::len).sum();
            let offset = start + error.column().max(1) - 1;
            Problem::new("The claims are not correct JSON.")
                .hint("Check the quotation marks and the commas before the position.")
                .in_field("source")
                .at(place::character(text, offset))
        })?;
        let mut names = BTreeSet::new();
        for (name, _) in &claims.0 {
            if !names.insert(name) {
                return Err(Problem::new(format!("The claim \"{name}\" occurs twice."))
                    .hint("Remove one of the two claims.")
                    .in_field("source"));
            }
        }
        Ok(claims)
    }

    /// Returns the JSON object without spaces between the values. The numbers replace or
    /// complete the claims.
    pub fn with_numbers(&self, numbers: &[(&str, i64)]) -> String {
        let new = |name: &str| numbers.iter().find(|(new, _)| *new == name);
        let mut values: Vec<_> = self
            .0
            .iter()
            .map(|(name, value)| {
                let value = new(name).map_or_else(|| compact(value), |(_, new)| new.to_string());
                (name.as_str(), value)
            })
            .collect();
        for (name, number) in numbers {
            if !self.0.iter().any(|(present, _)| present == name) {
                values.push((name, number.to_string()));
            }
        }
        let values: Vec<_> = values
            .into_iter()
            .map(|(name, value)| format!("{}:{value}", serde_json::Value::from(name)))
            .collect();
        format!("{{{}}}", values.join(","))
    }
}

/// Removes the spaces between the values of a correct JSON text.
fn compact(json: &str) -> String {
    let mut in_string = false;
    let mut is_escaped = false;
    json.chars()
        .filter(|character| {
            if in_string {
                in_string = is_escaped || *character != '"';
                is_escaped = !is_escaped && *character == '\\';
                return true;
            }
            in_string = *character == '"';
            !character.is_ascii_whitespace()
        })
        .collect()
}

impl<'de: 'a, 'a> Deserialize<'de> for Claims<'a> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Object;

        impl<'de> Visitor<'de> for Object {
            type Value = Vec<(String, &'de str)>;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("an object")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut values = Vec::new();
                while let Some((name, value)) = map.next_entry::<String, &'de RawValue>()? {
                    values.push((name, value.get()));
                }
                Ok(values)
            }
        }

        deserializer.deserialize_map(Object).map(Self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indentation_keeps_the_values() {
        // `json.dumps(json.loads(text), indent=2)` of Python has the same result, except
        // for the escape and the number.
        let text =
            r#"{"b":[1.0,{}, [ ] ,{"a":"x, {y}\"\\"}],"a":12345678901234567890123,"c":"\u00e9"}"#;
        let expected = r#"{
  "b": [
    1.0,
    {},
    [],
    {
      "a": "x, {y}\"\\"
    }
  ],
  "a": 12345678901234567890123,
  "c": "\u00e9"
}"#;
        assert_eq!(pretty(text), expected);
        assert_eq!(pretty(expected), expected);
        assert_eq!(pretty("1"), "1");
        assert_eq!(pretty(" {} "), "{}");
    }

    #[test]
    fn new_numbers_keep_the_position_of_a_claim() {
        let claims = Claims::read(r#"{ "exp" : 1, "a" : [ 1, " b " ] }"#).unwrap();
        let text = claims.with_numbers(&[("iat", 2), ("exp", 3)]);
        assert_eq!(text, r#"{"exp":3,"a":[1," b "],"iat":2}"#);
        assert_eq!(Claims::read("{}").unwrap().with_numbers(&[]), "{}");
    }
}
