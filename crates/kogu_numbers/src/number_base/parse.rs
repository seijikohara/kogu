//! Reads numbers.

use kogu_tool::{Problem, format, place};
use num_bigint::{BigInt, Sign};

/// The most characters of a number. The time for all bases grows with the square of the
/// length, and the limit keeps it below a second.
const LENGTH_LIMIT: usize = 100_000;
/// The number of digits between two commas.
const GROUP: usize = 3;

/// A number, and the way the tool read it.
#[derive(Debug)]
pub(super) enum Number {
    /// A number without a fraction.
    Whole {
        value: BigInt,
        /// The base of the digits.
        base: u32,
        /// The reason for the base. Empty if the text or the user names the base.
        reading: &'static str,
    },
    /// A number with a fraction or with an exponent. The text has the syntax of Rust.
    Fraction(String),
}

/// A character of the number, and its position in the source.
type Character = (usize, char);

/// Reads a number. The tool detects the base if `selected` is `None`.
///
/// # Errors
///
/// Returns a problem with the position of the wrong character.
pub(super) fn read(text: &str, selected: Option<u32>) -> Result<Number, Problem> {
    if text.len() > LENGTH_LIMIT {
        return Err(Problem::new(format!(
            "The number has more than {} characters.",
            format::number(LENGTH_LIMIT as u64)
        ))
        .hint("Use a shorter number."));
    }
    let characters: Vec<Character> = text
        .char_indices()
        .filter(|(_, c)| !c.is_whitespace() && *c != '_' && *c != '\'')
        .collect();
    let (is_negative, digits) = match characters.as_slice() {
        [(_, '-' | '−'), digits @ ..] => (true, digits),
        [(_, '+'), digits @ ..] => (false, digits),
        digits => (false, digits),
    };
    if matches!(selected, None | Some(10))
        && let Some(fraction) = fraction(digits, selected.is_none())
    {
        let sign = if is_negative { "-" } else { "" };
        return Ok(Number::Fraction(format!("{sign}{fraction}")));
    }
    let (digits, base, reading) = base(digits, selected);
    let without_commas;
    let digits = if base == 10 && digits.iter().any(|(_, c)| *c == ',') {
        without_commas = remove_commas(text, digits)?;
        &without_commas
    } else {
        digits
    };
    if digits.is_empty() {
        return Err(Problem::new("The text has no digits.").hint("Type at least one digit."));
    }
    if let Some((offset, wrong)) = digits.iter().find(|(_, c)| !c.is_digit(base)) {
        let hint = match (selected, base) {
            (None, _) => "Correct the character, or select the base of the number.",
            _ => "Correct the character, or select another base.",
        };
        return Err(Problem::new(format!(
            "The character {wrong} is not a digit of base {base}."
        ))
        .hint(hint)
        .at(place::character(text, *offset)));
    }
    let digits: Vec<u8> = digits
        .iter()
        .filter_map(|(_, c)| c.to_digit(base))
        .filter_map(|digit| u8::try_from(digit).ok())
        .collect();
    let sign = if is_negative { Sign::Minus } else { Sign::Plus };
    let value = BigInt::from_radix_be(sign, &digits, base);
    Ok(Number::Whole {
        value: value.unwrap_or_default(),
        base,
        reading,
    })
}

/// Returns the digits without the signs for the base, the base, and the reason for it.
fn base(digits: &[Character], selected: Option<u32>) -> (&[Character], u32, &'static str) {
    let prefix = match digits {
        [(_, '0'), (_, 'x' | 'X'), ..] => Some(16),
        [(_, '0'), (_, 'b' | 'B'), ..] => Some(2),
        [(_, '0'), (_, 'o' | 'O'), ..] => Some(8),
        _ => None,
    };
    if let Some(base) = prefix.filter(|base| selected.is_none_or(|selected| selected == *base)) {
        return (&digits[2..], base, "");
    }
    if selected.is_none_or(|selected| selected == 16)
        && let [rest @ .., (_, 'h' | 'H')] = digits
        && rest.iter().all(|(_, c)| c.is_ascii_hexdigit())
    {
        return (rest, 16, "");
    }
    if let Some(selected) = selected {
        return (digits, selected, "");
    }
    let is_hexadecimal = digits.iter().all(|(_, c)| c.is_ascii_hexdigit());
    if is_hexadecimal && digits.iter().any(|(_, c)| c.is_ascii_alphabetic()) {
        return (
            digits,
            16,
            "The number is hexadecimal, because it contains letters from a to f.",
        );
    }
    (digits, 10, "")
}

/// Returns a number with a point, with an exponent, or without a finite value. A number
/// such as `1e3` can be hexadecimal, so `needs_sign` requires a point or a sign in it.
fn fraction(digits: &[Character], needs_sign: bool) -> Option<String> {
    let text: String = digits.iter().map(|(_, c)| *c).collect();
    let lower = text.to_ascii_lowercase();
    if matches!(lower.as_str(), "nan" | "inf" | "infinity") {
        return Some(lower);
    }
    let has_point = lower.contains('.');
    let has_exponent = lower.contains("e-") || lower.contains("e+");
    if !has_point && !has_exponent && (needs_sign || !lower.contains('e')) {
        return None;
    }
    let is_number = |c: char| c.is_ascii_digit() || ".e+-".contains(c);
    (lower.chars().all(is_number) && lower.parse::<f64>().is_ok()).then_some(lower)
}

/// Removes the commas between groups of 3 digits.
fn remove_commas(text: &str, digits: &[Character]) -> Result<Vec<Character>, Problem> {
    let groups: Vec<_> = digits.split(|(_, c)| *c == ',').collect();
    let is_correct = groups.iter().enumerate().all(|(index, group)| {
        group.len() == GROUP || index == 0 && (1..GROUP).contains(&group.len())
    });
    if is_correct {
        return Ok(groups.concat());
    }
    let comma = digits.iter().find(|(_, c)| *c == ',');
    let offset = comma.map_or(0, |(offset, _)| *offset);
    Err(
        Problem::new("A comma can only separate groups of 3 digits.")
            .hint("Use a point before the fraction.")
            .at(place::character(text, offset)),
    )
}
