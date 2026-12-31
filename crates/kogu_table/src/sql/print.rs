//! Changes the white space and the case of keywords, and nothing else.

use std::ops::Range;

use kogu_tool::{Control, Problem};

use super::{
    dialect::Dialect,
    layout::{Layout, is_block, is_laid_out},
    lexer::tokenize,
    spacing::separates,
    split::split_tokens,
    token::{Token, TokenKind},
};

/// The deepest level that gets more indentation. A text with more levels is not a real
/// statement, and its indentation would fill the memory.
const DEEPEST_LEVEL: usize = 100;

/// The case that the formatter gives to keywords.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum KeywordCase {
    /// `SELECT`.
    #[default]
    Upper,
    /// `select`.
    Lower,
    /// The case in the text.
    Preserve,
}

/// The style of the formatted text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Style {
    /// The case of the keywords. Types and functions keep their case.
    pub keyword_case: KeywordCase,
    /// The number of spaces for each level.
    pub indent: usize,
    /// The formatter puts the items of a longer list in separate lines.
    pub line_width: usize,
    /// Each statement has one line.
    pub is_compact: bool,
}

/// The keywords that some dialects do not reserve, and that are rarely names. The
/// formatter changes the case of a word that can be a name only for this list,
/// because the case of a name can have a meaning.
const STRUCTURE: [&str; 59] = [
    "ADD",
    "ALTER",
    "ALWAYS",
    "APPLY",
    "BEGIN",
    "BETWEEN",
    "BY",
    "CASCADE",
    "CASE",
    "CAST",
    "COMMIT",
    "CONFLICT",
    "CROSS",
    "DELETE",
    "DESC",
    "DROP",
    "DUPLICATE",
    "END",
    "EXCEPT",
    "EXISTS",
    "EXPLAIN",
    "FETCH",
    "FOLLOWING",
    "FULL",
    "GENERATED",
    "IF",
    "INNER",
    "INSERT",
    "INTERSECT",
    "LATERAL",
    "LEFT",
    "LIKE",
    "MATCHED",
    "MATERIALIZED",
    "NATURAL",
    "NOTHING",
    "NULLS",
    "OFFSET",
    "ONLY",
    "OUTER",
    "OVER",
    "PARTITION",
    "PRECEDING",
    "RANGE",
    "RECURSIVE",
    "RETURNING",
    "RIGHT",
    "ROLLBACK",
    "ROWS",
    "SET",
    "TEMPORARY",
    "TRANSACTION",
    "TRUNCATE",
    "UNBOUNDED",
    "UPDATE",
    "USING",
    "VALUES",
    "VIEW",
    "WITH",
];
/// Words that are often names, with the words before them that show a keyword.
const STRUCTURE_AFTER: [(&str, &[&str]); 4] = [
    ("KEY", &["PRIMARY", "FOREIGN", "UNIQUE", "DUPLICATE"]),
    ("NEXT", &["FETCH"]),
    ("FIRST", &["FETCH", "NULLS"]),
    ("LAST", &["NULLS"]),
];

/// A formatted script.
#[derive(Debug)]
pub(crate) struct Formatted {
    pub text: String,
    pub statements: usize,
}

/// Formats a script.
///
/// The result has the same tokens as the text, with the same comments. Only the
/// white space and the case of keywords differ. A statement with a body, such as
/// `CREATE FUNCTION`, keeps its lines. The function returns `None` if it cannot keep
/// the tokens.
///
/// # Errors
///
/// Returns a problem if the user canceled the tool.
pub(crate) fn format(
    dialect: Dialect,
    text: &str,
    options: &Style,
    control: &Control,
) -> Result<Option<Formatted>, Problem> {
    let result = Printer::format(dialect, text, options, control)?;
    Ok(has_same_tokens(dialect, text, &result.text).then_some(result))
}

/// Reports whether both texts have the same tokens. The case of keywords can
/// differ.
fn has_same_tokens(dialect: Dialect, left: &str, right: &str) -> bool {
    let (left_tokens, right_tokens) = (tokenize(dialect, left), tokenize(dialect, right));
    left_tokens.len() == right_tokens.len()
        && left_tokens.iter().zip(&right_tokens).all(|(a, b)| {
            let (a_text, b_text) = (a.text(left), b.text(right));
            a.kind == b.kind
                && (a_text == b_text
                    || a.kind == TokenKind::Keyword && a_text.eq_ignore_ascii_case(b_text))
        })
}

/// Writes tokens with new white space.
pub(super) struct Printer<'a> {
    pub dialect: Dialect,
    pub text: &'a str,
    pub tokens: &'a [Token],
    pub options: &'a Style,
    output: String,
}

impl<'a> Printer<'a> {
    fn new(dialect: Dialect, text: &'a str, tokens: &'a [Token], options: &'a Style) -> Self {
        Self {
            dialect,
            text,
            tokens,
            options,
            output: String::with_capacity(text.len()),
        }
    }

    /// Formats the text without a check of the result.
    fn format(
        dialect: Dialect,
        text: &str,
        options: &Style,
        control: &Control,
    ) -> Result<Formatted, Problem> {
        let tokens = tokenize(dialect, text);
        control.check()?;
        let mut printer = Printer::new(dialect, text, &tokens, options);
        let parts = split_tokens(dialect, text, &tokens);
        let statements = parts.len();
        let mut next = 0;
        for part in parts {
            control.check()?;
            printer.copy(next..part.start);
            printer.start_statement(part.start);
            next = part.end;
            if options.is_compact || printer.is_simple_line(&part) {
                printer.write_line(part);
            } else if is_laid_out(text, &tokens[part.clone()]) {
                Layout::new(&mut printer, part).print(control)?;
            } else {
                printer.write(part.start);
                printer.copy(part.start + 1..part.end);
            }
        }
        printer.copy(next..tokens.len());
        let mut result = printer.output;
        let end = tokens.last().map_or(text.len(), |last| last.range.end);
        if text[end..].contains('\n') {
            result.push('\n');
        }
        Ok(Formatted {
            text: result,
            statements,
        })
    }

    /// Reports whether the statement has no lines of its own and one line in the text.
    fn is_simple_line(&self, part: &Range<usize>) -> bool {
        let tokens = &self.tokens[part.clone()];
        !is_laid_out(self.text, tokens)
            && !is_block(self.text, tokens)
            && !(part.start + 1..part.end).any(|index| self.gap(index).contains('\n'))
    }

    /// Writes a statement in one line. Only a comment to the end of a line needs more.
    fn write_line(&mut self, part: Range<usize>) {
        for index in part.clone() {
            if index > part.start {
                if self.is_after_line_comment(index) || self.joins_strings(index) {
                    self.output.push('\n');
                } else {
                    self.separate(index);
                }
            }
            self.write(index);
        }
    }

    /// Reports whether the token continues the string before it. PostgreSQL joins two
    /// strings only if a line break is between them.
    pub fn joins_strings(&self, index: usize) -> bool {
        let is_string = |index: usize| self.tokens[index].kind == TokenKind::String;
        index > 0 && is_string(index) && is_string(index - 1) && self.gap(index).contains('\n')
    }

    /// Returns the white space before the token in the text.
    pub fn gap(&self, index: usize) -> &'a str {
        let start = index
            .checked_sub(1)
            .map_or(0, |previous| self.tokens[previous].range.end);
        &self.text[start..self.tokens[index].range.start]
    }

    /// Writes the tokens with the white space of the text.
    fn copy(&mut self, range: Range<usize>) {
        for index in range {
            let token = &self.tokens[index];
            // A semicolon follows the statement directly, unless a comment to the
            // end of the line is before it.
            let is_semicolon = token.kind == TokenKind::Separator && token.text(self.text) == ";";
            if is_semicolon && !self.is_after_line_comment(index) {
                self.write(index);
                continue;
            }
            if !self.output.is_empty() {
                let gap = self.gap(index);
                self.output.push_str(gap);
            }
            self.write(index);
        }
    }

    /// Starts a line for the next statement. One blank line stays.
    fn start_statement(&mut self, index: usize) {
        if !self.output.is_empty() {
            let has_blank_line =
                !self.options.is_compact && self.gap(index).matches('\n').count() > 1;
            self.output
                .push_str(if has_blank_line { "\n\n" } else { "\n" });
        }
    }

    /// Starts a line at the level.
    pub fn start_line(&mut self, level: usize) {
        self.output.push('\n');
        let spaces = level.min(DEEPEST_LEVEL) * self.options.indent;
        self.output.extend(std::iter::repeat_n(' ', spaces));
    }

    /// Writes a space if the token needs one after the previous token.
    pub fn separate(&mut self, index: usize) {
        if separates(self, index) {
            self.output.push(' ');
        }
    }

    /// Writes the token without white space.
    pub fn write(&mut self, index: usize) {
        let token = self.tokens[index].text(self.text);
        match self.options.keyword_case {
            KeywordCase::Upper if self.changes_case(index) => {
                self.output.push_str(&token.to_ascii_uppercase());
            }
            KeywordCase::Lower if self.changes_case(index) => {
                self.output.push_str(&token.to_ascii_lowercase());
            }
            _ => self.output.push_str(token),
        }
    }

    /// Reports whether a comment to the end of the line is before the token.
    pub fn is_after_line_comment(&self, index: usize) -> bool {
        let previous = index.checked_sub(1).map(|index| &self.tokens[index]);
        previous.is_some_and(|previous| {
            previous.kind == TokenKind::Comment && !previous.text(self.text).starts_with(['/', '*'])
        })
    }

    fn changes_case(&self, index: usize) -> bool {
        let token = &self.tokens[index];
        let word = token.text(self.text);
        let is_after =
            |words: &[&str]| index > 0 && self.tokens[index - 1].is_any(self.text, words);
        token.kind == TokenKind::Keyword
            && (self.dialect.is_reserved(word)
                || token.is_any(self.text, &STRUCTURE) && !is_after(&["AS"])
                || STRUCTURE_AFTER
                    .iter()
                    .any(|(key, before)| token.is_word(self.text, key) && is_after(before)))
    }
}

#[cfg(test)]
#[path = "print_tests.rs"]
mod tests;
