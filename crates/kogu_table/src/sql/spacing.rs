//! Decides where a space separates two tokens in a line.

use super::{
    dialect::Dialect,
    lexer::postgres_operator_length,
    print::Printer,
    token::{Token, TokenKind},
};

/// The operators with a space on both sides, between two operands.
const BINARY: [&str; 29] = [
    "=", "==", "<=>", "<>", "!=", "<", ">", "<=", ">=", "+", "-", "*", "/", "%", "||", "&&", ":=",
    "=>", "&", "|", "<<", ">>", "~", "~*", "!~", "!~*", "@>", "<@", "+=",
];
/// The words that are never the name of a function. `IN(1)` gets a space, and
/// `COUNT(1)` gets none.
const NOT_FUNCTIONS: [&str; 32] = [
    "ALL",
    "AND",
    "ANY",
    "AS",
    "BY",
    "CASE",
    "DISTINCT",
    "ELSE",
    "EXISTS",
    "FROM",
    "HAVING",
    "IN",
    "INTO",
    "IS",
    "JOIN",
    "LIKE",
    "LIMIT",
    "NOT",
    "ON",
    "OR",
    "OVER",
    "RETURNING",
    "SELECT",
    "SET",
    "SOME",
    "THEN",
    "UNION",
    "USING",
    "VALUES",
    "WHEN",
    "WHERE",
    "WITH",
];

/// Reports whether a space separates the token from the previous token.
pub(super) fn separates(printer: &Printer, index: usize) -> bool {
    let Some(before) = index.checked_sub(1) else {
        return false;
    };
    let text = printer.text;
    let (previous, token) = (&printer.tokens[before], &printer.tokens[index]);
    let is_previous = |operators: &[&str]| {
        operators
            .iter()
            .any(|operator| previous.is_operator(text, operator))
    };
    let is_token = |operators: &[&str]| {
        operators
            .iter()
            .any(|operator| token.is_operator(text, operator))
    };
    let has_gap = !printer.gap(index).is_empty();
    // "?#" is an operator in PostgreSQL, and a placeholder before a comment in MySQL.
    if !has_gap && previous.text(text) == "?" && token.text(text).starts_with('#') {
        return false;
    }
    if previous.kind == TokenKind::Comment || token.kind == TokenKind::Comment {
        return true;
    }
    if token.text(text) == ";" {
        return false;
    }
    if is_token(&[",", ")", "]", ".", "..", "::"]) || is_previous(&["(", "[", ".", "..", "::"]) {
        return false;
    }
    if is_previous(&[","]) {
        return true;
    }
    if is_token(&["("]) {
        // MySQL reads "COUNT (1)" and "COUNT(1)" in different ways.
        let is_operator = previous.kind == TokenKind::Operator && !is_previous(&[")"]);
        return has_gap
            || previous.is_any(text, &NOT_FUNCTIONS)
            || is_operator && is_binary(printer, before);
    }
    if !has_gap && (ends_with_mark(printer, before) || joins(printer, before)) {
        return false;
    }
    match (previous.kind, token.kind) {
        (_, TokenKind::Operator) if is_binary(printer, index) => true,
        (TokenKind::Operator, _) if is_binary(printer, before) => true,
        (TokenKind::Operator, TokenKind::Operator) => has_gap,
        // "-1", "'user'@'host'", and "a[1]" keep their form.
        (TokenKind::Operator, _) => has_gap || is_previous(&[")", "]"]),
        // "ARRAY[1]" has no space, and "SELECT *" has one.
        (_, TokenKind::Operator) => {
            has_gap || previous.kind == TokenKind::Keyword && !is_token(&["["])
        }
        _ => true,
    }
}

/// Reports whether the operator ends with a mark that is the start of a name for
/// another server, as in `a<@b`.
fn ends_with_mark(printer: &Printer, index: usize) -> bool {
    let token = &printer.tokens[index];
    printer.dialect == Dialect::Standard
        && token.kind == TokenKind::Operator
        && token.text(printer.text).ends_with(['@', '#'])
}

/// Reports whether PostgreSQL reads the token and the next one as one operator. The
/// selected dialect does not always fit the text, so such tokens stay together.
fn joins(printer: &Printer, index: usize) -> bool {
    let token = &printer.tokens[index];
    // SQL Server reads a bare "@" as a name, and MySQL reads "?" as a placeholder.
    let is_mark = |token: &Token| {
        token.kind == TokenKind::Operator || token.text(printer.text).trim_matches('@').is_empty()
    };
    let next = printer.tokens.get(index + 1);
    (is_mark(token) || token.text(printer.text) == "?")
        && next.is_some_and(|next| is_mark(next) && next.range.start == token.range.end)
        && postgres_operator_length(&printer.text[token.range.start..]) > token.range.len()
}

/// Reports whether the token is an operator between two operands.
fn is_binary(printer: &Printer, index: usize) -> bool {
    let token = &printer.tokens[index];
    let is_known = BINARY
        .iter()
        .any(|operator| token.is_operator(printer.text, operator));
    let Some(before) = index.checked_sub(1).filter(|_| is_known) else {
        return false;
    };
    if joins(printer, before) || joins(printer, index) {
        return false;
    }
    let previous = &printer.tokens[before];
    let ends_operand = match previous.kind {
        TokenKind::Operator => {
            previous.is_operator(printer.text, ")") || previous.is_operator(printer.text, "]")
        }
        // "THEN -1" has a sign. "NULL - 1" has an operator.
        TokenKind::Keyword => {
            !printer.dialect.is_reserved(previous.text(printer.text))
                || previous.is_any(printer.text, &["NULL", "TRUE", "FALSE", "END", "DEFAULT"])
        }
        TokenKind::Comment | TokenKind::Separator | TokenKind::Command => false,
        _ => true,
    };
    let next = printer.tokens.get(index + 1);
    // "*" selects all columns in "SELECT t.*, a" and "COUNT(*)".
    let is_star = token.is_operator(printer.text, "*")
        && next.is_none_or(|next| {
            [")", ","]
                .iter()
                .any(|operator| next.is_operator(printer.text, operator))
        });
    ends_operand && !is_star
}
