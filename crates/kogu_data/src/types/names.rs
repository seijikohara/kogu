//! Creates names for a program from the keys of a value.

use std::collections::{HashMap, HashSet};

/// The name if a key has no letters and no digits.
const UNNAMED: &str = "value";

/// The plurals without a regular form, and the number of bytes after the singular. Zero is
/// for a word that has no other singular.
const IRREGULAR: [(&str, usize); 9] = [
    ("aliases", 2),
    ("caches", 1),
    ("children", 3),
    ("cookies", 1),
    ("movies", 1),
    ("news", 0),
    ("series", 0),
    ("species", 0),
    ("statuses", 2),
];

/// Returns whether each language permits a character in a name.
fn is_common(character: char) -> bool {
    character.is_ascii_digit() || unicode_ident::is_xid_start(character)
}

/// Splits a text into words. A sign, and a capital letter after a small one, start a word.
/// The text `HTTPServer` has two words.
fn words(text: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    // Go and Kotlin do not permit marks such as a separate accent in a name.
    let is_mark = |c: char| c != '_' && !is_common(c) && unicode_ident::is_xid_continue(c);
    let mut characters = text.chars().filter(|c| !is_mark(*c)).peekable();
    let mut previous = None;
    while let Some(character) = characters.next() {
        if !is_common(character) {
            previous = None;
            continue;
        }
        let is_start = previous.is_none_or(|previous: char| {
            let is_before_small = characters.peek().is_some_and(|next| next.is_lowercase());
            character.is_uppercase() && (!previous.is_uppercase() || is_before_small)
        });
        match words.last_mut() {
            Some(word) if !is_start => word.push(character),
            _ => words.push(character.to_string()),
        }
        previous = Some(character);
    }
    words
}

/// Returns a word with a capital letter at its start.
fn capitalized(word: &str) -> String {
    let mut characters = word.chars();
    characters.next().map_or_else(String::new, |first| {
        first.to_uppercase().collect::<String>() + &characters.as_str().to_lowercase()
    })
}

/// Returns a name such as `FirstName`.
pub fn pascal(text: &str) -> String {
    pascal_with(text, &[])
}

/// Returns a name such as `FirstName` or `UserID`. The words in `capitals` have only capital
/// letters.
pub fn pascal_with(text: &str, capitals: &[&str]) -> String {
    let word = |word: &String| {
        let upper = word.to_uppercase();
        if capitals.contains(&upper.as_str()) {
            upper
        } else {
            capitalized(word)
        }
    };
    words(text).iter().map(word).collect()
}

/// Returns a name such as `firstName`.
pub fn camel(text: &str) -> String {
    let words = words(text);
    let mut names = words.iter();
    let first = names.next().map(|word| word.to_lowercase());
    let rest = names.map(|word| capitalized(word));
    first.into_iter().chain(rest).collect()
}

/// Returns a name such as `first_name`.
pub fn snake(text: &str) -> String {
    let words: Vec<_> = words(text).iter().map(|word| word.to_lowercase()).collect();
    words.join("_")
}

/// Returns the name for one entry of a list, such as `item` for `items`.
pub fn singular(text: &str) -> Option<String> {
    let without = |count: usize| text.get(..text.len().checked_sub(count)?);
    for (plural, cut) in IRREGULAR {
        let start = text.len().checked_sub(plural.len());
        let end = start.and_then(|start| text.get(start..));
        if end.is_some_and(|end| end.eq_ignore_ascii_case(plural)) {
            return without(cut).filter(|_| cut > 0).map(str::to_owned);
        }
    }
    let stem = text.strip_suffix('s')?;
    if let Some(stem) = stem.strip_suffix("ie") {
        return (stem.len() > 1).then(|| format!("{stem}y"));
    }
    if ["sse", "xe", "che", "she"]
        .iter()
        .any(|end| stem.ends_with(end))
    {
        return without(2).map(str::to_owned);
    }
    let is_plural = stem.len() > 1 && !stem.ends_with(['s', 'u', 'i']);
    is_plural.then(|| stem.to_owned())
}

/// Returns a name for a type. A name of the user stays if it is a name in a program.
pub fn type_name(text: &str) -> String {
    let is_name =
        text.starts_with(char::is_uppercase) && text.chars().all(|c| c == '_' || is_common(c));
    if is_name {
        return text.to_owned();
    }
    let name = pascal(text);
    match name.chars().next() {
        None => pascal(UNNAMED),
        Some(first) if first.is_ascii_digit() => format!("T{name}"),
        Some(_) => name,
    }
}

/// Finds a free name.
#[derive(Debug, Default)]
struct Free {
    used: HashSet<String>,
    /// The next number for a name. Many equal names stay fast.
    numbers: HashMap<String, u64>,
}

impl Free {
    /// Returns the name, or the name with a number if another one has the name. The case of
    /// the letters has no effect.
    fn add(&mut self, name: &str) -> String {
        let key = name.to_lowercase();
        if self.used.insert(key.clone()) {
            return name.to_owned();
        }
        let number = self.numbers.entry(key).or_insert(1);
        loop {
            *number += 1;
            let other = format!("{name}{number}");
            if self.used.insert(other.to_lowercase()) {
                return other;
            }
        }
    }
}

/// The names of the types.
#[derive(Debug)]
pub struct Names {
    reserved: &'static [&'static str],
    free: Free,
}

impl Names {
    /// Creates a list with names that a type cannot have. Their case has no effect.
    pub fn new(reserved: &'static [&'static str]) -> Self {
        Self {
            reserved,
            free: Free::default(),
        }
    }

    /// Returns a name that no other type has.
    pub fn add(&mut self, name: &str) -> String {
        if self
            .reserved
            .iter()
            .any(|other| other.eq_ignore_ascii_case(name))
        {
            return self.free.add(&format!("{name}Value"));
        }
        self.free.add(name)
    }
}

/// Returns a different name for each key of an object.
///
/// `convert` creates the name in the usual form of the language. A name in `reserved` gets
/// an underscore at its end. A key that is already in the usual form keeps its name.
pub fn property_names<'k>(
    keys: impl Iterator<Item = &'k str>,
    convert: fn(&str) -> String,
    reserved: &[&str],
) -> Vec<String> {
    let names = keys.map(|key| {
        let mut name = convert(key);
        if name.is_empty() {
            name = convert(UNNAMED);
        }
        if name.starts_with(|c: char| c.is_ascii_digit()) {
            name.insert(0, '_');
        }
        if reserved.contains(&name.as_str()) {
            name.push('_');
        }
        (name == key, name)
    });
    let mut names: Vec<_> = names.collect();
    let mut free = Free::default();
    for is_first in [true, false] {
        for (is_same, name) in &mut names {
            if *is_same == is_first {
                *name = free.add(name);
            }
        }
    }
    names.into_iter().map(|(_, name)| name).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_becomes_a_name_in_each_form() {
        for (key, upper, lower, line) in [
            ("first-name", "FirstName", "firstName", "first_name"),
            ("firstName", "FirstName", "firstName", "first_name"),
            ("HTTPServer", "HttpServer", "httpServer", "http_server"),
            ("user_id", "UserId", "userId", "user_id"),
            ("a.b c", "ABC", "aBC", "a_b_c"),
            (
                "Address2Line",
                "Address2Line",
                "address2Line",
                "address2_line",
            ),
            ("名前", "名前", "名前", "名前"),
            ("élan vital", "ÉlanVital", "élanVital", "élan_vital"),
            ("e\u{301}lan", "Elan", "elan", "elan"),
            ("x²Ⓐy", "XY", "xY", "x_y"),
            ("@id", "Id", "id", "id"),
            ("", "", "", ""),
            ("😀", "", "", ""),
        ] {
            assert_eq!(pascal(key), upper);
            assert_eq!(camel(key), lower);
            assert_eq!(snake(key), line);
        }
        assert_eq!(pascal_with("user_id", &["ID"]), "UserID");
    }

    #[test]
    fn a_plural_has_a_singular() {
        for (plural, expected) in [
            ("items", Some("item")),
            ("categories", Some("category")),
            ("addresses", Some("address")),
            ("boxes", Some("box")),
            ("houses", Some("house")),
            ("address", None),
            ("status", None),
            ("statuses", Some("status")),
            ("userCookies", Some("userCookie")),
            ("Children", Some("Child")),
            ("TimeSeries", None),
            ("databases", Some("database")),
            ("analysis", None),
            ("data", None),
            ("s", None),
            ("ties", None),
            ("名前s", Some("名前")),
        ] {
            assert_eq!(singular(plural).as_deref(), expected, "{plural}");
        }
    }

    #[test]
    fn two_keys_never_have_the_same_name() {
        let keys = ["a-b", "a_b", "aB", "aB2", "class", "1st", "", "!"];
        let names = property_names(keys.into_iter(), camel, &["class"]);
        let expected = [
            "aB3", "aB4", "aB", "aB2", "class_", "_1st", "value", "value2",
        ];
        assert_eq!(names, expected);
        let mut names = Names::new(&["String"]);
        assert_eq!(names.add("String"), "StringValue");
        assert_eq!(names.add("Item"), "Item");
        assert_eq!(names.add("ITEM"), "ITEM2");
        assert_eq!(names.add("Item"), "Item3");
    }

    #[test]
    fn a_type_has_a_valid_name() {
        for (text, expected) in [
            ("Root", "Root"),
            ("HTTPServer", "HTTPServer"),
            ("Order_V2", "Order_V2"),
            ("my order", "MyOrder"),
            ("2nd", "T2nd"),
            ("", "Value"),
            ("注文", "注文"),
        ] {
            assert_eq!(type_name(text), expected);
        }
    }
}
