//! The types of YAML texts without quotes.
//!
//! The reader uses the core schema of YAML 1.2, <https://yaml.org/spec/1.2.2/#103-core-schema>.

use crate::{
    json,
    value::{Kind, NotFinite},
};

/// The words that YAML 1.1 reads as a truth value. A writer puts them into quotes, because
/// many programs still use the version.
const OLD_BOOLS: &[&str] = &["y", "n", "yes", "no", "on", "off"];

/// Returns the value of a text without quotes.
pub fn resolve(text: &str) -> Kind {
    match text {
        "" | "~" | "null" | "Null" | "NULL" => Kind::Null,
        "true" | "True" | "TRUE" => Kind::Bool(true),
        "false" | "False" | "FALSE" => Kind::Bool(false),
        ".inf" | ".Inf" | ".INF" | "+.inf" | "+.Inf" | "+.INF" => {
            Kind::NotFinite(NotFinite::Infinity)
        }
        "-.inf" | "-.Inf" | "-.INF" => Kind::NotFinite(NotFinite::NegativeInfinity),
        ".nan" | ".NaN" | ".NAN" => Kind::NotFinite(NotFinite::Nan),
        _ => number(text).map_or_else(|| Kind::text(text), Kind::Number),
    }
}

/// Returns a number of YAML in the syntax of JSON.
fn number(text: &str) -> Option<String> {
    // The most common texts are words, so the first character decides at once.
    if !text.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '+' | '-' | '.')) {
        return None;
    }
    if let Some(digits) = text.strip_prefix("0x") {
        return whole(digits, 16);
    }
    if let Some(digits) = text.strip_prefix("0o") {
        return whole(digits, 8);
    }
    decimal(text)
}

/// Returns a whole number with another base. A number with more than 128 bits stays a text.
pub fn whole(digits: &str, base: u32) -> Option<String> {
    let is_digits = digits.chars().all(|c| c.is_digit(base));
    let number = is_digits.then(|| u128::from_str_radix(digits, base));
    number?.ok().map(|number| number.to_string())
}

/// Returns a decimal number in the syntax of JSON. JSON has no positive sign, no additional
/// zeros at the start, and no point without digits at both sides.
pub fn decimal(text: &str) -> Option<String> {
    let (sign, digits) = match text.as_bytes().first()? {
        b'-' => ("-", &text[1..]),
        b'+' => ("", &text[1..]),
        _ => ("", text),
    };
    let end = digits.find(['e', 'E']).unwrap_or(digits.len());
    let (mantissa, exponent) = digits.split_at(end);
    let (whole, fraction) = match mantissa.split_once('.') {
        Some(("", "")) => return None,
        Some((whole, "")) => (whole, ".0".to_owned()),
        Some((whole, fraction)) => (whole, format!(".{fraction}")),
        None => (mantissa, String::new()),
    };
    if mantissa.is_empty() {
        return None;
    }
    let whole = whole.trim_start_matches('0');
    let whole = if whole.starts_with(|c: char| c.is_ascii_digit()) {
        whole
    } else if whole.is_empty() {
        "0"
    } else {
        return None;
    };
    let number = format!("{sign}{whole}{fraction}{exponent}");
    json::is_number(&number).then_some(number)
}

/// Returns whether a text needs no quotes, and stays a text for each version of YAML.
pub fn is_plain_text(text: &str, is_in_flow: bool) -> bool {
    has_plain_form(text, is_in_flow) && !is_other_type(text)
}

/// Returns whether a text can stand without quotes. The function does not look at its type.
pub fn has_plain_form(text: &str, is_in_flow: bool) -> bool {
    let Some(first) = text.chars().next() else {
        return false;
    };
    let second = text.chars().nth(1);
    let is_sign = matches!(first, '-' | '?' | ':') && second.is_none_or(|c| c.is_whitespace());
    let is_indicator = matches!(
        first,
        ',' | '['
            | ']'
            | '{'
            | '}'
            | '#'
            | '&'
            | '*'
            | '!'
            | '|'
            | '>'
            | '\''
            | '"'
            | '%'
            | '@'
            | '`'
    );
    let is_flow_sign = |c| matches!(c, ',' | '[' | ']' | '{' | '}');
    !is_sign
        && !is_indicator
        && !text.starts_with("---")
        && !text.starts_with("...")
        && !text.ends_with(char::is_whitespace)
        && !text.starts_with(char::is_whitespace)
        && !text.ends_with(':')
        && !text.contains(": ")
        && !text.contains(":\t")
        && !text.contains(" #")
        && !text.contains("\t#")
        && text.chars().all(is_printable)
        && !(is_in_flow
            && (text.contains(is_flow_sign) || text.contains(":,") || first == ':' || first == '?'))
}

/// Returns whether YAML shows a character without an escape. Line breaks need an escape.
pub fn is_printable(character: char) -> bool {
    !character.is_control()
        && !matches!(
            character,
            '\u{2028}' | '\u{2029}' | '\u{feff}' | '\u{fffe}' | '\u{ffff}'
        )
}

/// Returns whether a version of YAML reads a text as another type.
fn is_other_type(text: &str) -> bool {
    if !matches!(resolve(text), Kind::Text(_)) {
        return true;
    }
    if text == "<<" || text == "=" {
        return true;
    }
    if OLD_BOOLS.iter().any(|word| text.eq_ignore_ascii_case(word)) {
        return true;
    }
    // YAML 1.1 has dates, numbers with underscores, and numbers with the base 60.
    let starts_as_number = text
        .trim_start_matches(['+', '-'])
        .starts_with(|c: char| c.is_ascii_digit());
    let is_part = |c: char| c.is_ascii_digit() || matches!(c, '-' | ':' | '_' | '.' | '+' | ' ');
    let has_sign = text.contains(['-', ':', '_']);
    starts_as_number && (has_sign && text.chars().all(is_part) || is_date_time(text))
        || is_old_number(text)
}

/// Returns whether only YAML 1.1 reads a text as a number. The version permits underscores
/// between the digits, a sign before each base, and the base 2.
fn is_old_number(text: &str) -> bool {
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    digits.starts_with(|c: char| c.is_ascii_digit() || c == '.')
        && (digits.starts_with("0b") || number(&digits.replace('_', "")).is_some())
}

/// Returns whether YAML 1.1 reads a number with the base 8, and gets another value than
/// YAML 1.2. An example is `0644`, a usual form for the permissions of a file.
pub fn is_old_octal(text: &str) -> bool {
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    // One digit has the same value with both bases.
    digits.starts_with('0')
        && digits.trim_start_matches('0').len() > 1
        && digits.bytes().all(|digit| matches!(digit, b'0'..=b'7'))
}

/// Returns whether a text starts with a date and a time, such as `2026-12-31T10:00:00Z`.
fn is_date_time(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() > 10
        && bytes[4] == b'-'
        && matches!(bytes[10], b'T' | b't' | b' ')
        && bytes[..4].iter().all(u8::is_ascii_digit)
}

/// Returns a text in double quotes.
pub fn quote(text: &str) -> String {
    let quoted = json::quote(text);
    if quoted.chars().all(is_printable) {
        return quoted;
    }
    let mut result = String::with_capacity(quoted.len());
    for character in quoted.chars() {
        if is_printable(character) {
            result.push(character);
        } else {
            // All characters without a form are in the first plane.
            result.push_str(&format!("\\u{:04x}", u32::from(character)));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cases are from the examples 10.2 to 10.9 of the specification.
    #[test]
    fn the_core_schema_decides_the_type() {
        let number = |text: &str| Kind::Number(text.to_owned());
        let cases = [
            ("~", Kind::Null),
            ("NULL", Kind::Null),
            ("nUll", Kind::text("nUll")),
            ("True", Kind::Bool(true)),
            ("yes", Kind::text("yes")),
            ("0", number("0")),
            ("0o7", number("7")),
            ("0x3A", number("58")),
            ("-19", number("-19")),
            ("+12", number("12")),
            ("0123", number("123")),
            ("00", number("0")),
            ("0.", number("0.0")),
            ("-0.0", number("-0.0")),
            (".5", number("0.5")),
            ("+12e03", number("12e03")),
            ("-2E+05", number("-2E+05")),
            ("1.10", number("1.10")),
            ("12345678901234567890", number("12345678901234567890")),
            (".inf", Kind::NotFinite(NotFinite::Infinity)),
            ("-.Inf", Kind::NotFinite(NotFinite::NegativeInfinity)),
            (".NAN", Kind::NotFinite(NotFinite::Nan)),
            ("0xZ", Kind::text("0xZ")),
            ("0x", Kind::text("0x")),
            ("1.2.3", Kind::text("1.2.3")),
            ("1_000", Kind::text("1_000")),
            ("-", Kind::text("-")),
            (".", Kind::text(".")),
            ("1e", Kind::text("1e")),
            ("-a", Kind::text("-a")),
            ("+-1", Kind::text("+-1")),
        ];
        for (text, expected) in cases {
            assert_eq!(resolve(text), expected, "{text}");
        }
    }

    #[test]
    fn a_text_with_another_meaning_needs_quotes() {
        for text in [
            "",
            " a",
            "a ",
            "1",
            "true",
            "null",
            "~",
            "yes",
            "No",
            "on",
            "y",
            "2026-12-31",
            "2026-12-31T10:00:00Z",
            "12:30",
            "1_000",
            "0b11",
            "-",
            "- a",
            "? a",
            ": a",
            "a: b",
            "a:",
            "a #b",
            "#a",
            "&a",
            "*a",
            "!a",
            "|",
            ">",
            "'a",
            "\"a",
            "%a",
            "@a",
            "`a",
            "[a",
            "{a",
            "---",
            "a\nb",
            "a\u{7f}",
            "\u{feff}a",
            "<<",
            ".5",
        ] {
            assert!(!is_plain_text(text, false), "{text}");
        }
        for text in [
            "a",
            "a b",
            "a:b",
            "a#b",
            "-a",
            "http://example.com/?a=1&b=2",
            "値",
            "a, b",
            "1.2.3",
            "1st",
            "192.0.2.1",
            "😀",
        ] {
            assert!(is_plain_text(text, false), "{text}");
        }
        assert!(!is_plain_text("a, b", true));
        assert!(!is_plain_text("a]", true));
    }

    /// Psych of Ruby 2.6 reads YAML 1.1. It returns numbers for the first texts, except for
    /// `.5_0`, which is a number in <https://yaml.org/type/float.html>. The others stay texts.
    #[test]
    fn a_number_of_an_older_version_needs_quotes() {
        for text in [
            "12:30:00",
            "12:30:00.5",
            "0x1_F",
            "-0x1F",
            "+0x1_F",
            "0b1_0",
            "-0b11",
            "1_0.5e+3",
            "0_7",
            ".5_0",
        ] {
            assert!(!is_plain_text(text, false), "{text}");
        }
        for text in ["_1", "1_a", "a_1", "-a_1", "0x_G", "12:30pm"] {
            assert!(is_plain_text(text, false), "{text}");
        }
    }

    #[test]
    fn a_character_without_a_form_has_an_escape() {
        assert_eq!(
            quote("a\u{7f}\u{85}\u{feff}é"),
            "\"a\\u007f\\u0085\\ufeffé\""
        );
    }
}
