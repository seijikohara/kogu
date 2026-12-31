//! Splits an XPath into its signs and words.

use std::ops::Range;

use kogu_tool::Problem;

use super::super::problem;
use crate::xml::{is_name_part, is_name_start};

/// A sign or a word of a query with its place.
#[derive(Clone, Debug, PartialEq)]
pub struct Token<'a> {
    /// The content.
    pub kind: TokenKind<'a>,
    /// The bytes in the query.
    pub place: Range<usize>,
}

/// The type of a token.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TokenKind<'a> {
    /// A text without its quotes.
    Literal(&'a str),
    /// A number.
    Number(f64),
    /// An operator. A name such as `and` is an operator only after an operand.
    Operator(&'static str),
    /// A bracket, a comma, or a sign of a path.
    Sign(&'static str),
    /// The name of an element, a function, or an axis. A name can end with `:*`.
    Name(&'a str),
    /// The star for all names.
    Star,
}

/// The signs that are not operators. A longer sign is before its start.
const SIGNS: &[&str] = &["::", "..", "(", ")", "[", "]", "@", ",", ".", "$"];

/// The operators with signs. The path signs are in the list, because a star after them is
/// not a multiplication.
const OPERATORS: &[&str] = &["//", "/", "|", "+", "-", "!=", "<=", ">=", "=", "<", ">"];

/// The operators with names.
const WORDS: &[&str] = &["and", "or", "mod", "div"];

/// Splits a query.
///
/// # Errors
///
/// Returns a problem at a text without an end, or at a sign that XPath does not have.
pub fn split(query: &str) -> Result<Vec<Token<'_>>, Problem> {
    let mut tokens: Vec<Token> = Vec::new();
    let mut start = 0;
    while let Some(first) = query[start..].chars().next() {
        let rest = &query[start..];
        if first.is_ascii_whitespace() {
            start += 1;
            continue;
        }
        let has_operand = tokens.last().is_some_and(|token| match token.kind {
            TokenKind::Operator(_) => false,
            TokenKind::Sign(sign) => matches!(sign, ")" | "]" | "." | ".."),
            _ => true,
        });
        let (kind, length) = token(rest, first, has_operand).ok_or_else(|| {
            if matches!(first, '"' | '\'') {
                problem("The text has no closing quote.")
                    .hint(format!("Add {first} after the text."))
                    .at(start..query.len())
            } else {
                problem(format!("XPath has no sign {first}."))
                    .hint("Check the query at the mark.")
                    .at(start..start + first.len_utf8())
            }
        })?;
        tokens.push(Token {
            kind,
            place: start..start + length,
        });
        start += length;
    }
    Ok(tokens)
}

fn token(rest: &str, first: char, has_operand: bool) -> Option<(TokenKind<'_>, usize)> {
    if matches!(first, '"' | '\'') {
        let text = &rest[1..];
        let end = text.find(first)?;
        return Some((TokenKind::Literal(&text[..end]), end + 2));
    }
    let digits = rest.trim_start_matches('.');
    if rest.len() - digits.len() <= 1 && digits.starts_with(|c: char| c.is_ascii_digit()) {
        let length = number_length(rest);
        return Some((TokenKind::Number(rest[..length].parse().ok()?), length));
    }
    if first == '*' {
        let kind = if has_operand {
            TokenKind::Operator("*")
        } else {
            TokenKind::Star
        };
        return Some((kind, 1));
    }
    if let Some(sign) = SIGNS.iter().find(|sign| rest.starts_with(**sign)) {
        return Some((TokenKind::Sign(sign), sign.len()));
    }
    if let Some(sign) = OPERATORS.iter().find(|sign| rest.starts_with(**sign)) {
        return Some((TokenKind::Operator(sign), sign.len()));
    }
    if !is_name_start(first) || first == ':' {
        return None;
    }
    let length = name_length(rest);
    let name = &rest[..length];
    let word = WORDS.iter().find(|word| has_operand && **word == name);
    Some((
        word.map_or(TokenKind::Name(name), |word| TokenKind::Operator(word)),
        length,
    ))
}

fn number_length(rest: &str) -> usize {
    let digits = |text: &str| text.bytes().take_while(u8::is_ascii_digit).count();
    let whole = digits(rest);
    if rest[whole..].starts_with('.') {
        whole + 1 + digits(&rest[whole + 1..])
    } else {
        whole
    }
}

/// Returns the bytes of a name with its prefix. Two colons start an axis, and are not a part
/// of the name.
fn name_length(rest: &str) -> usize {
    let word = |text: &str| -> usize {
        text.chars()
            .take_while(|c| is_name_part(*c) && *c != ':')
            .map(char::len_utf8)
            .sum()
    };
    let first = word(rest);
    let after = &rest[first..];
    if !after.starts_with(':') || after.starts_with("::") {
        return first;
    }
    if after[1..].starts_with('*') {
        return first + 2;
    }
    if after[1..].starts_with(is_name_start) {
        first + 1 + word(&after[1..])
    } else {
        first
    }
}
