//! Tells SQL statements from other texts.

use kogu_tool::format as texts;

use super::{
    dialect::Dialect,
    lexer::tokenize,
    split::split_tokens,
    token::{Token, TokenKind},
};

/// The part of the text that decides, in bytes.
const HEAD: usize = 4096;
/// The longest text whose statements the function counts, in bytes.
const COUNT_LIMIT: usize = 65_536;
/// The most names in a row in SQL, as in `users AS u` without the keyword. A sentence
/// has longer rows of words.
const MOST_NAMES: usize = 2;

const STARTS: [&str; 7] = [
    "SELECT", "INSERT", "UPDATE", "DELETE", "CREATE", "WITH", "ALTER",
];
const OBJECTS: [&str; 16] = [
    "TABLE",
    "VIEW",
    "INDEX",
    "FUNCTION",
    "PROCEDURE",
    "PROC",
    "TRIGGER",
    "DATABASE",
    "SCHEMA",
    "SEQUENCE",
    "TYPE",
    "ROLE",
    "USER",
    "EXTENSION",
    "EVENT",
    "DOMAIN",
];
/// Words that sentences contain, and that are never bare names in a statement.
const SENTENCE_WORDS: [&str; 5] = ["the", "your", "this", "these", "our"];

/// Describes a text that starts with an SQL statement.
pub(super) fn describe(text: &str) -> Option<String> {
    let head = &text[..text.floor_char_boundary(HEAD)];
    // A comment can be before the first word.
    let start = head.trim_start_matches('\u{feff}').trim_start();
    if !start.starts_with(|c: char| c.is_ascii_alphabetic() || "-/#(".contains(c)) {
        return None;
    }
    let tokens = tokenize(Dialect::Standard, head);
    let code: Vec<_> = tokens
        .iter()
        .filter(|token| token.kind != TokenKind::Comment)
        .collect();
    let first = STARTS
        .into_iter()
        .find(|word| code.first().is_some_and(|token| token.is_word(head, word)))?;
    let end = code
        .iter()
        .position(|token| token.kind == TokenKind::Separator)
        .unwrap_or(code.len());
    let statement = Statement {
        text: head,
        tokens: &code[..end],
    };
    if !statement.has_form(first) || statement.is_sentence() {
        return None;
    }
    if text.len() > COUNT_LIMIT {
        return Some("SQL script".to_owned());
    }
    let tokens = tokenize(Dialect::Standard, text);
    Some(match split_tokens(Dialect::Standard, text, &tokens).len() {
        0 | 1 => format!("SQL statement with {first}"),
        count => format!("SQL script with {}", texts::count(count, "statement")),
    })
}

struct Statement<'a> {
    text: &'a str,
    tokens: &'a [&'a Token],
}

impl Statement<'_> {
    fn is(&self, index: usize, words: &[&str]) -> bool {
        let token = self.tokens.get(index);
        token.is_some_and(|token| token.is_any(self.text, words))
    }

    fn has(&self, words: &[&str]) -> bool {
        self.tokens
            .iter()
            .any(|token| token.is_any(self.text, words))
    }

    fn has_operator(&self, operator: &str) -> bool {
        let mut tokens = self.tokens.iter();
        tokens.any(|token| token.is_operator(self.text, operator))
    }

    /// Reports whether the words after the first one belong to its statement.
    fn has_form(&self, first: &str) -> bool {
        match first {
            "SELECT" => {
                let is_value = self.tokens.get(1).is_some_and(|token| {
                    !matches!(token.kind, TokenKind::Identifier | TokenKind::Keyword)
                        && !token.is_any(self.text, &["FROM"])
                });
                self.tokens.len() > 1 && (is_value || self.has(&["FROM"]))
            }
            "INSERT" => self.has(&["INTO"]) && self.has(&["VALUES", "SELECT", "SET", "DEFAULT"]),
            "UPDATE" => self.has(&["SET"]) && self.has_operator("="),
            "DELETE" => self.is(1, &["FROM"]) || self.is(2, &["FROM"]),
            "WITH" => {
                let name = if self.is(1, &["RECURSIVE"]) { 2 } else { 1 };
                let is_named = self.tokens.get(name).is_some_and(|token| {
                    matches!(
                        token.kind,
                        TokenKind::Identifier | TokenKind::QuotedIdentifier | TokenKind::Keyword
                    )
                });
                is_named
                    && self.has(&["AS"])
                    && self.has_operator("(")
                    && self.has(&["SELECT", "INSERT", "UPDATE", "DELETE", "VALUES"])
            }
            "CREATE" => {
                let object = (1..6).any(|index| self.is(index, &OBJECTS));
                object
                    && (self.has_operator("(") || self.has(&["AS", "ON"]) || self.tokens.len() <= 5)
            }
            "ALTER" => self.is(1, &OBJECTS) && self.tokens.len() > 3,
            _ => false,
        }
    }

    /// Reports whether the text is a sentence, such as `Select the best one from each`.
    fn is_sentence(&self) -> bool {
        let mut names = 0;
        for token in self.tokens {
            let is_name = token.kind == TokenKind::Identifier;
            names = if is_name { names + 1 } else { 0 };
            if names > MOST_NAMES || is_name && token.is_any(self.text, &SENTENCE_WORDS) {
                return true;
            }
        }
        false
    }
}
