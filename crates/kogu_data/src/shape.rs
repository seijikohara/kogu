//! Finds the common type of several values.
//!
//! A list has one type for all of its entries. If the entries are objects, a key that some of
//! them do not have is optional.

use std::collections::HashMap;

use kogu_tool::{Control, Problem};

use crate::value::{Kind, Node};

/// The highest whole number for which a floating-point number has all smaller ones.
const MAX_EXACT: u64 = 1 << 53;

/// The types of the values at one place.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shape {
    /// Whether a value is null.
    pub has_null: bool,
    /// Whether a value is a truth value.
    pub has_boolean: bool,
    /// The size of the whole numbers.
    pub whole: Option<Whole>,
    /// Whether a whole number is below zero.
    pub has_negative: bool,
    /// Whether a number has a point or an exponent.
    pub has_fraction: bool,
    /// The form of the texts.
    pub text: Option<Form>,
    /// The type of the entries in the lists. The type of empty lists has no values.
    pub items: Option<Box<Self>>,
    /// The keys of the objects.
    pub object: Option<Object>,
}

/// The size of a whole number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Whole {
    /// A floating-point number with 64 bits contains the number exactly.
    Exact,
    /// The number has at most 64 bits with a sign.
    Signed,
    /// The positive number needs all 64 bits.
    Unsigned,
    /// The number needs more than 64 bits.
    Huge,
}

/// The form of a text. The names of the forms are from JSON Schema.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// A date and a time with an offset, such as `2026-12-31T09:30:00Z`.
    DateTime,
    /// A date, such as `2026-12-31`.
    Date,
    /// A UUID.
    Uuid,
    /// An email address.
    Email,
    /// An address with a scheme, such as `https://example.com`.
    Uri,
    /// Another text, or texts with several forms.
    Other,
}

/// The keys of one or more objects.
#[derive(Clone, Debug, Default)]
pub struct Object {
    /// The keys in the order of their first occurrence.
    pub fields: Vec<Field>,
    /// The number of objects.
    count: usize,
    positions: HashMap<String, usize>,
}

/// The order of the keys has no effect on the type.
impl PartialEq for Object {
    fn eq(&self, other: &Self) -> bool {
        self.fields.len() == other.fields.len()
            && self.fields.iter().all(|field| {
                other.field(&field.key).is_some_and(|same| {
                    self.is_optional(field) == other.is_optional(same) && field.shape == same.shape
                })
            })
    }
}

impl Eq for Object {}

/// A key with the types of its values.
#[derive(Clone, Debug)]
pub struct Field {
    /// The key.
    pub key: String,
    /// The types.
    pub shape: Shape,
    count: usize,
}

impl Object {
    /// Returns whether an object does not have a key.
    pub const fn is_optional(&self, field: &Field) -> bool {
        field.count < self.count
    }

    fn field(&self, key: &str) -> Option<&Field> {
        self.fields.get(*self.positions.get(key)?)
    }
}

impl Shape {
    /// Finds the type of a value. A single element of XML can be a list with one entry, so
    /// `is_xml` combines both types.
    ///
    /// # Errors
    ///
    /// Returns a problem if the user canceled the tool.
    pub fn of(nodes: &[Node], is_xml: bool, control: &Control) -> Result<Self, Problem> {
        let mut shape = Self::default();
        for node in nodes {
            shape.add(node, control)?;
        }
        if is_xml {
            shape.combine_lists();
        }
        Ok(shape)
    }

    fn add(&mut self, node: &Node, control: &Control) -> Result<(), Problem> {
        match &node.kind {
            Kind::Null => self.has_null = true,
            Kind::Bool(_) => self.has_boolean = true,
            Kind::NotFinite(_) => self.has_fraction = true,
            Kind::Number(number) if number.contains(['.', 'e', 'E']) => self.has_fraction = true,
            Kind::Number(number) => {
                let whole = if let Ok(number) = number.parse::<i64>() {
                    if number.unsigned_abs() <= MAX_EXACT {
                        Whole::Exact
                    } else {
                        Whole::Signed
                    }
                } else if number.parse::<u64>().is_ok() {
                    Whole::Unsigned
                } else {
                    Whole::Huge
                };
                self.whole = self.whole.max(Some(whole));
                self.has_negative |= number.starts_with('-');
            }
            Kind::Text(text) | Kind::Date(text) => {
                // After two different forms, the search for the form is not necessary.
                if self.text != Some(Form::Other) {
                    self.add_form(form(text));
                }
            }
            Kind::List(items) => {
                control.check()?;
                let shape = self.items.get_or_insert_default();
                for item in items {
                    shape.add(item, control)?;
                }
            }
            Kind::Map(members) => {
                control.check()?;
                let object = self.object.get_or_insert_default();
                object.count += 1;
                for member in members {
                    let position = match object.positions.get(&member.key) {
                        Some(position) => *position,
                        None => {
                            let position = object.fields.len();
                            object.positions.insert(member.key.clone(), position);
                            object.fields.push(Field {
                                key: member.key.clone(),
                                shape: Self::default(),
                                count: 0,
                            });
                            position
                        }
                    };
                    let field = &mut object.fields[position];
                    field.count += 1;
                    field.shape.add(&member.value, control)?;
                }
            }
        }
        Ok(())
    }

    fn add_form(&mut self, form: Form) {
        self.text = Some(match self.text {
            Some(known) if known != form => Form::Other,
            _ => form,
        });
    }

    /// Adds the types of another place.
    fn merge(&mut self, other: Self) {
        self.has_null |= other.has_null;
        self.has_boolean |= other.has_boolean;
        self.has_fraction |= other.has_fraction;
        self.has_negative |= other.has_negative;
        self.whole = self.whole.max(other.whole);
        if let Some(form) = other.text {
            self.add_form(form);
        }
        if let Some(items) = other.items {
            self.items.get_or_insert_default().merge(*items);
        }
        if let Some(other) = other.object {
            let object = self.object.get_or_insert_default();
            object.count += other.count;
            for field in other.fields {
                if let Some(position) = object.positions.get(&field.key) {
                    let known = &mut object.fields[*position];
                    known.count += field.count;
                    known.shape.merge(field.shape);
                } else {
                    object
                        .positions
                        .insert(field.key.clone(), object.fields.len());
                    object.fields.push(field);
                }
            }
        }
    }

    /// Moves the other types at a place with a list into the type of its entries.
    fn combine_lists(&mut self) {
        if let Some(mut items) = self.items.take() {
            items.merge(std::mem::take(self));
            items.combine_lists();
            self.items = Some(items);
        }
        if let Some(object) = &mut self.object {
            for field in &mut object.fields {
                field.shape.combine_lists();
            }
        }
    }
}

/// Returns the form of a text.
fn form(text: &str) -> Form {
    if is_date(text) {
        Form::Date
    } else if is_date_time(text) {
        Form::DateTime
    } else if is_uuid(text) {
        Form::Uuid
    } else if is_uri(text) {
        Form::Uri
    } else if is_email(text) {
        Form::Email
    } else {
        Form::Other
    }
}

/// Returns whether a text has the signs of a pattern. The sign `0` permits each digit.
fn has_pattern(text: &str, pattern: &str) -> bool {
    text.len() == pattern.len()
        && text
            .bytes()
            .zip(pattern.bytes())
            .all(|(byte, sign)| match sign {
                b'0' => byte.is_ascii_digit(),
                sign => byte == sign,
            })
}

/// Returns the number at two or more digits.
fn number_at(text: &str, start: usize, end: usize) -> u32 {
    let digits = text.get(start..end);
    digits.and_then(|digits| digits.parse().ok()).unwrap_or(0)
}

fn is_date(text: &str) -> bool {
    if !has_pattern(text, "0000-00-00") {
        return false;
    }
    let year = number_at(text, 0, 4);
    let is_leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match number_at(text, 5, 7) {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days).contains(&number_at(text, 8, 10))
}

fn is_date_time(text: &str) -> bool {
    let Some((date, time)) = text.split_once(['T', 't']) else {
        return false;
    };
    let clock = |text: &str| number_at(text, 0, 2) < 24 && number_at(text, 3, 5) < 60;
    if !is_date(date) || time.len() < 9 || !time.is_ascii() {
        return false;
    }
    let (time, rest) = time.split_at(8);
    let offset = match rest.strip_prefix('.') {
        Some(rest) => {
            let offset = rest.trim_start_matches(|c: char| c.is_ascii_digit());
            if offset.len() == rest.len() {
                return false;
            }
            offset
        }
        None => rest,
    };
    let is_offset = matches!(offset, "Z" | "z")
        || (offset.starts_with(['+', '-'])
            && has_pattern(&offset[1..], "00:00")
            && clock(&offset[1..]));
    has_pattern(time, "00:00:00") && clock(time) && number_at(time, 6, 8) < 60 && is_offset
}

fn is_uuid(text: &str) -> bool {
    let mut lengths = [8, 4, 4, 4, 12].into_iter();
    text.split('-').all(|part| {
        lengths.next() == Some(part.len()) && part.bytes().all(|byte| byte.is_ascii_hexdigit())
    }) && lengths.next().is_none()
}

fn is_uri(text: &str) -> bool {
    let Some((scheme, rest)) = text.split_once("://") else {
        return false;
    };
    let is_scheme = scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    // The brackets are only for an address of IPv6, and a percent sign needs two digits. Such
    // texts are rare, so the function does not accept them.
    let is_rest = rest.starts_with(|c: char| c.is_ascii_alphanumeric())
        && rest
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-._~:/?@!$&'()*+,;=".contains(c));
    let authority = rest.split(['/', '?']).next().unwrap_or("");
    let port = authority.split_once(':').map_or("", |(_, port)| port);
    is_scheme && is_rest && port.bytes().all(|byte| byte.is_ascii_digit())
}

fn is_email(text: &str) -> bool {
    let Some((name, host)) = text.split_once('@') else {
        return false;
    };
    let is_part = |part: &str, signs: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || signs.contains(c))
            && part.starts_with(|c: char| c.is_ascii_alphanumeric())
            && part.ends_with(|c: char| c.is_ascii_alphanumeric())
    };
    name.split('.').all(|part| is_part(part, "_+-"))
        && host.contains('.')
        && host.split('.').all(|part| is_part(part, "-"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;

    fn shape(source: &str, is_xml: bool) -> Shape {
        let control = Control::default();
        let root = json::read(source, &control).unwrap().root;
        Shape::of(&[root], is_xml, &control).unwrap()
    }

    #[test]
    fn a_missing_key_is_optional() {
        let shape = shape(r#"[{"a":1,"b":null},{"a":1.5},{"c":[],"a":2}]"#, false);
        let object = shape.items.unwrap().object.unwrap();
        let fields: Vec<_> = object
            .fields
            .iter()
            .map(|field| (field.key.as_str(), object.is_optional(field)))
            .collect();
        assert_eq!(fields, [("a", false), ("b", true), ("c", true)]);
        let number = &object.fields[0].shape;
        assert!(number.has_fraction && number.whole == Some(Whole::Exact));
        assert_eq!(object.fields[2].shape.items, Some(Box::default()));
    }

    #[test]
    fn a_whole_number_has_a_size() {
        for (source, expected) in [
            ("-9007199254740992", Whole::Exact),
            ("9007199254740993", Whole::Signed),
            ("-9223372036854775808", Whole::Signed),
            ("[1,18446744073709551615]", Whole::Unsigned),
            ("[18446744073709551616,1]", Whole::Huge),
        ] {
            let shape = shape(source, false);
            let whole = shape.whole.or_else(|| shape.items?.whole);
            assert_eq!(whole, Some(expected), "{source}");
        }
    }

    #[test]
    fn a_single_element_of_xml_is_an_entry_of_a_list() {
        let source = r#"{"a":[{"b":"1"},{"b":["1","2"]}],"c":"x"}"#;
        let object = shape(source, true).object.unwrap();
        let items = object.fields[0].shape.items.as_ref().unwrap();
        let expected = Shape {
            items: Some(Box::new(Shape {
                text: Some(Form::Other),
                ..Shape::default()
            })),
            ..Shape::default()
        };
        assert_eq!(items.object.as_ref().unwrap().fields[0].shape, expected);
    }

    #[test]
    fn a_text_has_a_form() {
        for (text, expected) in [
            ("2026-12-31", Form::Date),
            ("2024-02-29", Form::Date),
            ("2026-02-29", Form::Other),
            ("2026-13-01", Form::Other),
            ("2026-12-31T09:30:00Z", Form::DateTime),
            ("2026-12-31T09:30:00.123+09:00", Form::DateTime),
            ("2026-12-31T09:30:00", Form::Other),
            ("2026-12-31T25:30:00Z", Form::Other),
            ("2026-12-31T09:30:00.Z", Form::Other),
            ("123e4567-e89b-12d3-a456-426614174000", Form::Uuid),
            ("123e4567-e89b-12d3-a456", Form::Other),
            ("https://example.com/a?b=c", Form::Uri),
            ("https://example.com:80a/", Form::Other),
            ("https://", Form::Other),
            ("aiko.mori@example.com", Form::Email),
            ("a@b", Form::Other),
            ("@example.com", Form::Other),
            ("名前@example.com", Form::Other),
            ("", Form::Other),
            ("日本語日本", Form::Other),
        ] {
            assert_eq!(form(text), expected, "{text}");
        }
    }
}
