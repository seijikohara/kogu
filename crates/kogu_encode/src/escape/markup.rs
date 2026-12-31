//! Character references of HTML and XML.

use std::{collections::HashMap, convert::Infallible, sync::LazyLock};

use encoding_rs::WINDOWS_1252;
use entities::ENTITIES;
use kogu_tool::Problem;

/// The longest name in the table, `CounterClockwiseContourIntegral;`.
const NAME_LIMIT: usize = 32;

/// The characters for each name. The names have no `&`, and most of them end with `;`.
static NAMES: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| {
    let names = ENTITIES.iter();
    names
        .map(|entity| (&entity.entity[1..], entity.characters))
        .collect()
});

/// Replaces the characters with a meaning in HTML. With `is_ascii`, the result has only
/// ASCII characters.
pub fn escape_html(text: &str, is_ascii: bool) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ if is_ascii && !character.is_ascii() => {
                escaped.push_str(&format!("&#x{:X};", u32::from(character)));
            }
            _ => escaped.push(character),
        }
    }
    escaped
}

/// Replaces the characters with a meaning in XML.
///
/// # Errors
///
/// Returns a problem for a character that XML 1.0 does not allow.
pub fn escape_xml(text: &str) -> Result<String, Problem> {
    let mut escaped = String::with_capacity(text.len());
    for (index, character) in text.char_indices() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            _ if !is_xml(character) => {
                return Err(Problem::new(format!(
                    "XML 1.0 does not allow the character U+{:04X}.",
                    u32::from(character)
                ))
                .hint("Remove the character.")
                .in_field("source")
                .at(index..index + character.len_utf8()));
            }
            _ => escaped.push(character),
        }
    }
    Ok(escaped)
}

/// Returns whether XML 1.0 allows the character.
fn is_xml(character: char) -> bool {
    match character {
        '\t' | '\n' | '\r' => true,
        '\u{fffe}' | '\u{ffff}' => false,
        _ => character >= ' ',
    }
}

/// A text without the character references of HTML.
#[derive(Debug)]
pub struct Unescaped {
    /// The text.
    pub text: String,
    /// The number of references that became U+FFFD.
    pub replaced: usize,
}

/// Replaces the character references of HTML. An unknown name stays, as in a browser. A
/// number without a character becomes U+FFFD, as the HTML Standard requires.
pub fn unescape_html(text: &str) -> Unescaped {
    let mut replaced = 0;
    let Ok(text) = replace::<Infallible>(text, |text, start| {
        if text[start + 1..].starts_with('#') {
            return Ok(number(text, start, false).map(|(value, end)| {
                let character = html_character(value).unwrap_or_else(|| {
                    replaced += 1;
                    char::REPLACEMENT_CHARACTER
                });
                (character.to_string(), end)
            }));
        }
        let rest = &text.as_bytes()[start + 1..];
        let name = rest.iter().take(NAME_LIMIT);
        let length = name.take_while(|byte| byte.is_ascii_alphanumeric()).count();
        let length = length + usize::from(rest.get(length) == Some(&b';'));
        // HTML also accepts some names without `;`, and then the longest one counts.
        let name = start + 1..start + 1 + length;
        let found = (2..=length).rev().find_map(|length| {
            let end = name.start + length;
            let characters = NAMES.get(&text[name.start..end])?;
            Some(((*characters).to_owned(), end))
        });
        Ok(found)
    });
    Unescaped { text, replaced }
}

/// Returns the character of a number in HTML.
fn html_character(value: u32) -> Option<char> {
    if let Ok(byte @ 0x80..=0x9F) = u8::try_from(value) {
        // HTML reads the numbers as Windows-1252 because of old pages.
        let bytes = [byte];
        let (text, _) = WINDOWS_1252.decode_without_bom_handling(&bytes);
        return text.chars().next();
    }
    char::from_u32(value).filter(|character| *character != '\0')
}

/// Replaces the character references of XML.
///
/// # Errors
///
/// Returns a problem for an unknown name and for a `&` without a reference.
pub fn unescape_xml(text: &str) -> Result<String, Problem> {
    replace(text, |text, start| {
        let rest = &text[start + 1..];
        let name = rest.find(|c: char| !c.is_alphanumeric() && c != '#');
        let end = start + 1 + name.unwrap_or(rest.len());
        let problem = |message: String, end: usize| {
            Problem::new(message)
                .hint("Write &amp; for the character &.")
                .in_field("source")
                .at(start..end)
        };
        if !text[end..].starts_with(';') || end == start + 1 {
            let message = "The character & starts no complete reference.";
            return Err(problem(message.to_owned(), end));
        }
        let character = match &text[start + 1..end] {
            "amp" => "&",
            "lt" => "<",
            "gt" => ">",
            "quot" => "\"",
            "apos" => "'",
            name if name.starts_with('#') => {
                let Some((value, end)) = number(text, start, true) else {
                    let message = format!("The reference &{name}; contains no number.");
                    return Err(problem(message, end + 1));
                };
                let character = char::from_u32(value).filter(|character| is_xml(*character));
                let Some(character) = character else {
                    let message =
                        format!("The reference {} is not a character.", &text[start..end]);
                    return Err(problem(message, end).hint("Correct the number of the character."));
                };
                return Ok(Some((character.to_string(), end)));
            }
            name => {
                return Err(problem(format!("XML has no name &{name};."), end + 1)
                    .hint("Use the number of the character, or use the format HTML."));
            }
        };
        Ok(Some((character.to_owned(), end + 1)))
    })
}

/// Replaces the references that `read` finds. It receives the position of each `&`, and
/// returns the characters and the position after the reference.
fn replace<E>(
    text: &str,
    mut read: impl FnMut(&str, usize) -> Result<Option<(String, usize)>, E>,
) -> Result<String, E> {
    let mut replaced = String::with_capacity(text.len());
    let mut index = 0;
    while let Some(offset) = text[index..].find('&') {
        let start = index + offset;
        replaced.push_str(&text[index..start]);
        if let Some((characters, end)) = read(text, start)? {
            replaced.push_str(&characters);
            index = end;
        } else {
            replaced.push('&');
            index = start + 1;
        }
    }
    replaced.push_str(&text[index..]);
    Ok(replaced)
}

/// Reads a reference with a number, such as `&#65;` or `&#x41;`. Returns the number and the
/// position after the reference. A number that is too large becomes the highest one.
fn number(text: &str, start: usize, is_xml: bool) -> Option<(u32, usize)> {
    let rest = &text[start + 2..];
    let is_hex = rest.starts_with('x') || (rest.starts_with('X') && !is_xml);
    let radix = if is_hex { 16 } else { 10 };
    let first = start + 2 + usize::from(is_hex);
    let length = text[first..]
        .chars()
        .take_while(|c| c.is_digit(radix))
        .count();
    if length == 0 {
        return None;
    }
    let last = first + length;
    let end = last + usize::from(text[last..].starts_with(';'));
    let value = u32::from_str_radix(&text[first..last], radix).unwrap_or(u32::MAX);
    Some((value, end))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_has_the_characters_of_python() {
        // The first value is the output of `html.escape` in Python 3.15, with the decimal
        // form of the apostrophe.
        assert_eq!(
            escape_html("<a href=\"x\">A & B's</a>", false),
            "&lt;a href=&quot;x&quot;&gt;A &amp; B&#39;s&lt;/a&gt;"
        );
        assert_eq!(escape_html("é🧰", true), "&#xE9;&#x1F9F0;");
        // The values are the output of `html.unescape`.
        let source =
            "&lt;&amp;&notit;&notin;&copy&#x80;&#128512;&NotEqualTilde;&foo;&ampx &AMP; &hellip;";
        assert_eq!(unescape_html(source).text, "<&¬it;∉©€😀≂̸&foo;&x & …");
        assert_eq!(
            unescape_html("a & b && &; &# &#x; &").text,
            "a & b && &; &# &#x; &"
        );
        assert_eq!(unescape_html("&#65&#x42;&値").text, "AB&値");
        let long = "&CounterClockwiseContourIntegral;";
        assert_eq!(unescape_html(long).text, "∳");
        // The HTML Standard defines 2231 names.
        assert_eq!(NAMES.len(), 2231);
    }

    #[test]
    fn a_number_without_a_character_becomes_the_replacement_character() {
        // The values are the output of `html.unescape` in Python 3.15. The HTML Standard
        // defines the same rule for the three groups of numbers.
        let source = "a&#0;b&#xD800;c&#xDFFF;d&#1114112;e&#x110000;f&#99999999999999999999;&#65;";
        let found = unescape_html(source);
        assert_eq!(
            found.text,
            "a\u{fffd}b\u{fffd}c\u{fffd}d\u{fffd}e\u{fffd}f\u{fffd}A"
        );
        assert_eq!(found.replaced, 6);
        // The numbers have a character, although Unicode assigns none to U+10FFFF.
        let found = unescape_html("&#xFFFD;&#x10FFFF;&#xD7FF;");
        assert_eq!(found.text, "\u{fffd}\u{10ffff}\u{d7ff}");
        assert_eq!(found.replaced, 0);
    }

    #[test]
    fn xml_has_five_names() {
        let escaped = "&lt;x a=&quot;v&quot;&gt;A &amp; B&apos;s&lt;/x&gt;";
        assert_eq!(escape_xml("<x a=\"v\">A & B's</x>").unwrap(), escaped);
        assert_eq!(unescape_xml(escaped).unwrap(), "<x a=\"v\">A & B's</x>");
        assert_eq!(unescape_xml("&#65;&#x42;値").unwrap(), "AB値");
        let place = |text: &str| unescape_xml(text).unwrap_err().place;
        assert_eq!(place("a&copy;"), Some(1..7));
        assert_eq!(place("a & b"), Some(2..3));
        assert_eq!(place("&#;"), Some(0..3));
        assert_eq!(place("&#1;"), Some(0..4));
        assert_eq!(place("&"), Some(0..1));
        assert_eq!(escape_xml("値\0").unwrap_err().place, Some(3..4));
    }
}
