//! Divides SQL text into tokens.

use super::{
    dialect::Dialect,
    token::{Open, Quote, Token, TokenKind},
};

/// The word that ends a batch in a script for SQL Server.
const BATCH_SEPARATOR: &str = "GO";
/// The command that changes the delimiter in a script for MySQL.
const DELIMITER_COMMAND: &str = "DELIMITER";
/// The operators with more than one character, the longest first. PostgreSQL has
/// more operators, and lets a user add an operator.
const LONG_OPERATORS: [&str; 25] = [
    "<=>", "->>", "->", "::", ":=", "..", "<=", ">=", "<>", "!=", "==", "!<", "!>", "||", "&&",
    "<<", ">>", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=",
];
/// The operators with one character that a name or a value can follow directly.
const SHORT_OPERATORS: &str = "+-*/<>=~!%&|^";
/// The operators of PostgreSQL that look like a common operator before a variable.
const AMBIGUOUS_OPERATORS: [&str; 2] = ["<@", "^@"];
/// The characters of an operator in PostgreSQL.
const POSTGRES_OPERATOR: &str = "+-*/<>=~!@#%^&|`?";
/// The longest operator in PostgreSQL, in bytes.
const LONGEST_OPERATOR: usize = 63;

/// Divides the whole text into tokens. Unfinished text gives tokens too: a string
/// without an end continues to the end of the text.
pub(crate) fn tokenize(dialect: Dialect, text: &str) -> Vec<Token> {
    Lexer::new(dialect, text).collect()
}

/// Returns the last token if it has no end, such as a string without its closing mark.
pub(crate) fn unfinished(dialect: Dialect, text: &str) -> Option<Token> {
    let mut lexer = Lexer::new(dialect, text);
    let last = lexer.by_ref().last();
    last.filter(|_| lexer.open != Open::Nothing)
}

struct Lexer<'a> {
    dialect: Dialect,
    text: &'a str,
    position: usize,
    /// Only white space is between the start of the line and the position.
    is_first_in_line: bool,
    open: Open,
    /// The delimiter that a MySQL script set in place of `;`.
    delimiter: Option<Box<str>>,
    /// The position is between `/*!` and `*/`. MySQL runs the text.
    in_conditional: bool,
}

impl Iterator for Lexer<'_> {
    type Item = Token;

    fn next(&mut self) -> Option<Token> {
        let start = self.position;
        let rest = self.rest();
        let space = &rest[..rest.len() - rest.trim_start().len()];
        self.is_first_in_line |= space.contains('\n');
        let start = start + space.len();
        self.position = start;
        if start == self.text.len() {
            return None;
        }
        let kind = self.scan();
        self.is_first_in_line = false;
        Some(self.token(kind, start))
    }
}

impl<'a> Lexer<'a> {
    fn new(dialect: Dialect, text: &'a str) -> Self {
        Self {
            dialect,
            text,
            position: 0,
            is_first_in_line: true,
            open: Open::Nothing,
            delimiter: None,
            in_conditional: false,
        }
    }

    fn token(&self, kind: TokenKind, start: usize) -> Token {
        Token {
            kind,
            range: start..self.position,
        }
    }

    fn rest(&self) -> &'a str {
        &self.text[self.position..]
    }

    /// Returns the byte at the distance from the position, or 0 after the end.
    fn peek(&self, distance: usize) -> u8 {
        let bytes = self.text.as_bytes();
        bytes.get(self.position + distance).copied().unwrap_or(0)
    }

    /// Moves over the text up to the end of the line.
    fn skip_line(&mut self) {
        let rest = self.rest();
        // PostgreSQL ends a comment at a carriage return too.
        let line = rest.split(['\n', '\r']).next().unwrap_or(rest);
        self.position += line.trim_end().len();
    }

    fn scan(&mut self) -> TokenKind {
        self.scan_separator()
            .or_else(|| self.scan_comment())
            .or_else(|| self.scan_quoted())
            .or_else(|| self.scan_parameter())
            .or_else(|| self.scan_number())
            .or_else(|| self.scan_word())
            .unwrap_or_else(|| self.scan_operator())
    }

    fn scan_separator(&mut self) -> Option<TokenKind> {
        if let Some(delimiter) = &self.delimiter {
            if self.rest().starts_with(&**delimiter) {
                self.position += delimiter.len();
                return Some(TokenKind::Separator);
            }
        } else if self.peek(0) == b';' {
            self.position += 1;
            return Some(TokenKind::Separator);
        }
        if !self.is_first_in_line {
            return None;
        }
        let line = self.rest().lines().next().unwrap_or_default();
        let has_delimiters = matches!(self.dialect, Dialect::Standard | Dialect::MySql);
        let has_batches = matches!(self.dialect, Dialect::Standard | Dialect::SqlServer);
        if has_delimiters && let Some(argument) = strip_word(line, DELIMITER_COMMAND) {
            let delimiter = argument.split_whitespace().next()?;
            self.delimiter = (delimiter != ";").then(|| delimiter.into());
            self.skip_line();
            return Some(TokenKind::Command);
        }
        let argument = strip_word(line, BATCH_SEPARATOR).filter(|_| has_batches)?;
        let count = argument.split("--").next().unwrap_or_default().trim_end();
        if !count.trim_start().bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        self.position += BATCH_SEPARATOR.len() + count.len();
        Some(TokenKind::Separator)
    }

    fn scan_comment(&mut self) -> Option<TokenKind> {
        let is_mysql = self.dialect == Dialect::MySql;
        match (self.peek(0), self.peek(1)) {
            // MySQL reads "1--1" as an expression.
            (b'-', b'-') if !is_mysql || self.peek(2) <= b' ' => self.skip_line(),
            (b'#', _) if is_mysql => self.skip_line(),
            // The mark is an operator in PostgreSQL. A comment keeps its line, so the
            // reading as a comment is safe for both servers.
            (b'#', next) if self.dialect == Dialect::Standard => {
                if !self.is_first_in_line && next > b' ' {
                    return None;
                }
                self.skip_line();
            }
            (b'/', b'*') if is_mysql && self.scan_conditional_start() => {}
            (b'/', b'*') => {
                self.position += 2;
                self.open = Open::Comment(1);
                self.continue_open();
            }
            (b'*', b'/') if self.in_conditional => {
                self.position += 2;
                self.in_conditional = false;
            }
            _ => return None,
        }
        Some(TokenKind::Comment)
    }

    /// Reads `/*!80000`, or `/*M!100100` of MariaDB. The server runs the text up to
    /// `*/`, so the text gives usual tokens.
    fn scan_conditional_start(&mut self) -> bool {
        let rest = self.rest();
        let Some(version) = ["/*!", "/*M!"]
            .iter()
            .find_map(|start| rest.strip_prefix(start))
        else {
            return false;
        };
        let after = version.trim_start_matches(|c: char| c.is_ascii_digit());
        self.position += rest.len() - after.len();
        self.in_conditional = true;
        true
    }

    fn scan_quoted(&mut self) -> Option<TokenKind> {
        let has_tags = matches!(self.dialect, Dialect::Standard | Dialect::Postgres);
        let tag = dollar_tag(self.rest()).filter(|_| has_tags);
        if let Some(tag) = tag {
            self.position += tag.len();
            self.open = Open::Dollar(tag.into());
        } else {
            let prefix = self.string_prefix_length();
            let quote = self.quote(prefix)?;
            self.position += prefix + 1;
            self.open = Open::Quoted(quote);
        }
        Some(self.continue_open())
    }

    /// Returns the length of a prefix such as `N` in `N'a'`.
    fn string_prefix_length(&self) -> usize {
        let is_quote = |byte| byte == b'\'';
        let first = self.peek(0).to_ascii_uppercase();
        let prefixes: &[u8] = match self.dialect {
            Dialect::MySql => b"NXB",
            Dialect::Postgres => b"EBXN",
            Dialect::Sqlite => b"X",
            Dialect::SqlServer => b"N",
            Dialect::Standard => b"BENX",
        };
        if prefixes.contains(&first) && is_quote(self.peek(1)) {
            1
        } else if matches!(self.dialect, Dialect::Standard | Dialect::Postgres)
            && first == b'U'
            && self.peek(1) == b'&'
            && (is_quote(self.peek(2)) || self.peek(2) == b'"')
        {
            2
        } else {
            0
        }
    }

    /// Returns how the token ends that starts after the prefix.
    fn quote(&self, prefix: usize) -> Option<Quote> {
        use Dialect::{MySql, Postgres, SqlServer, Sqlite, Standard};
        let mark = self.peek(prefix);
        let string = Quote {
            kind: TokenKind::String,
            close: mark,
            doubles: true,
            backslash: self.dialect == MySql,
        };
        let name = Quote {
            kind: TokenKind::QuotedIdentifier,
            backslash: false,
            ..string
        };
        match (mark, self.dialect) {
            (b'\'', Standard | Postgres) => Some(Quote {
                backslash: prefix == 1 && self.peek(0).eq_ignore_ascii_case(&b'E'),
                ..string
            }),
            (b'\'', _) | (b'"', MySql) => Some(string),
            (b'"', _) | (b'`', Standard | MySql | Sqlite) => Some(name),
            (b'[', SqlServer | Sqlite) => Some(Quote {
                close: b']',
                doubles: self.dialect == SqlServer,
                ..name
            }),
            // "a[1]" and "ARRAY[1]" contain an index and items, and "[a b]" is a name.
            (b'[', Standard)
                if !self.follows_name() && !self.text[..self.position].ends_with(')') =>
            {
                Some(Quote {
                    close: b']',
                    ..name
                })
            }
            _ => None,
        }
    }

    /// Moves to the end of the open token, or to the end of the text.
    fn continue_open(&mut self) -> TokenKind {
        match std::mem::take(&mut self.open) {
            Open::Nothing => TokenKind::Operator,
            Open::Comment(depth) => {
                self.continue_comment(depth);
                TokenKind::Comment
            }
            Open::Quoted(quote) => {
                self.continue_quoted(quote);
                quote.kind
            }
            Open::Dollar(tag) => {
                if let Some(length) = self.rest().find(&*tag) {
                    self.position += length + tag.len();
                } else {
                    self.position = self.text.len();
                    self.open = Open::Dollar(tag);
                }
                TokenKind::String
            }
        }
    }

    fn continue_comment(&mut self, mut depth: u32) {
        let nests = matches!(self.dialect, Dialect::Postgres | Dialect::SqlServer);
        while self.position < self.text.len() {
            match (self.peek(0), self.peek(1)) {
                (b'*', b'/') => {
                    self.position += 2;
                    depth -= 1;
                    if depth == 0 {
                        return;
                    }
                }
                (b'/', b'*') if nests => {
                    self.position += 2;
                    depth += 1;
                }
                _ => self.position += 1,
            }
        }
        self.open = Open::Comment(depth);
    }

    fn continue_quoted(&mut self, quote: Quote) {
        while self.position < self.text.len() {
            let byte = self.peek(0);
            self.position += 1;
            if byte == b'\\' && quote.backslash {
                let escaped = self.rest().chars().next().map_or(0, char::len_utf8);
                self.position += escaped;
            } else if byte == quote.close {
                if !(quote.doubles && self.peek(0) == quote.close) {
                    return;
                }
                self.position += 1;
            }
        }
        self.open = Open::Quoted(quote);
    }

    fn scan_parameter(&mut self) -> Option<TokenKind> {
        use Dialect::{MySql, Postgres, SqlServer, Sqlite, Standard};
        let marks = match (self.peek(0), self.dialect) {
            (b'?', Standard | MySql | Sqlite) | (b'$', Standard | Postgres | Sqlite) => 1,
            (b':', Standard | Sqlite) => 1,
            (b'@', Standard | MySql | SqlServer) if self.peek(1) == b'@' => 2,
            (b'@', Standard | MySql | SqlServer | Sqlite) => 1,
            _ => return None,
        };
        // "?" is a placeholder, and "?|" is an operator of jsonb.
        if self.dialect == Dialect::Standard
            && self.peek(0) == b'?'
            && self.common_operator_length() > 1
        {
            return None;
        }
        let name = &self.rest()[marks..];
        let length = match (self.peek(0), self.dialect) {
            (b'?', Standard | MySql) => 0,
            (b'?', _) | (b'$', Postgres) => length_while(name, |c| c.is_ascii_digit()),
            _ => self.word_length(self.position + marks),
        };
        if length == 0 && self.peek(0) != b'?' {
            return None;
        }
        self.position += marks + length;
        Some(TokenKind::Parameter)
    }

    fn scan_number(&mut self) -> Option<TokenKind> {
        let starts_with_point = self.peek(0) == b'.';
        if !self.peek(usize::from(starts_with_point)).is_ascii_digit() {
            return None;
        }
        // "t.1st" is a name after a period in MySQL.
        if starts_with_point && self.follows_name() {
            return None;
        }
        let rest = self.rest();
        let is_radix = self.peek(0) == b'0' && matches!(self.peek(1) | 32, b'x' | b'b' | b'o');
        let length = if is_radix {
            length_while(rest, |c| c.is_ascii_alphanumeric() || c == '_')
        } else {
            decimal_length(rest)
        };
        let after = &rest[length..];
        if self.dialect == Dialect::MySql
            && !rest[..length].contains('.')
            && after.starts_with(|c| self.continues_word(c))
            && !self.starts_delimiter(self.position + length)
        {
            return None;
        }
        self.position += length;
        Some(TokenKind::Number)
    }

    fn scan_word(&mut self) -> Option<TokenKind> {
        let rest = self.rest();
        let start = self.position;
        let length = self.word_length(start);
        if length == 0 {
            return None;
        }
        self.position += length;
        let is_qualified = match self.text[..start].bytes().last() {
            Some(b'.') => true,
            // The word can be the name of a variable, as in "a<@end".
            Some(b'@' | b'#') => self.dialect == Dialect::Standard,
            _ => false,
        };
        let is_qualifier = self.peek(0) == b'.' && !self.dialect.is_reserved(&rest[..length]);
        if !is_qualified && !is_qualifier && self.dialect.is_keyword(&rest[..length]) {
            Some(TokenKind::Keyword)
        } else {
            Some(TokenKind::Identifier)
        }
    }

    /// Returns the length of the word or the name that starts at a position, or 0.
    fn word_length(&self, start: usize) -> usize {
        let rest = &self.text[start..];
        // "END//" is a word and a delimiter.
        let end = rest.char_indices().find(|(index, c)| {
            !self.continues_word(*c)
                || self.starts_delimiter(start + index)
                || self.starts_hash_operator(start + index)
        });
        end.map_or(rest.len(), |(index, _)| index)
    }

    fn scan_operator(&mut self) -> TokenKind {
        let rest = self.rest();
        let length = match self.dialect {
            Dialect::Postgres => postgres_operator_length(rest),
            Dialect::Standard => self.common_operator_length(),
            _ => 0,
        };
        self.position += if length > 0 {
            length
        } else {
            let long = LONG_OPERATORS
                .iter()
                .find(|operator| rest.starts_with(**operator));
            // The text may contain a character that no dialect uses.
            let first = rest.chars().next().map_or(0, char::len_utf8);
            long.map_or(first, |operator| operator.len())
        };
        TokenKind::Operator
    }

    /// Returns the length of an operator with the rules of PostgreSQL, or 0. The
    /// operator ends before a mark of another server.
    fn common_operator_length(&self) -> usize {
        let length = postgres_operator_length(self.rest());
        let end = (1..length).find(|index| self.ends_common_operator(*index));
        end.unwrap_or(length)
    }

    /// Reports whether a name, a value, a comment, or a delimiter starts inside the
    /// characters of an operator. The operator starts at the position.
    fn ends_common_operator(&self, index: usize) -> bool {
        let (operator, after) = self.rest().split_at(index);
        let is_common = LONG_OPERATORS.contains(&operator)
            || operator.len() == 1 && SHORT_OPERATORS.contains(operator);
        let next = self.peek(index + 1);
        let is_ambiguous = || {
            let mut operators = AMBIGUOUS_OPERATORS.iter();
            next != b'@' && operators.any(|known| known.strip_suffix('@') == Some(operator))
        };
        match self.peek(index) {
            b'`' => true,
            // MySQL reads "=# text" as an operator and a comment.
            b'#' => next <= b' ' && !operator.ends_with('#'),
            b'?' => is_common,
            b'@' if is_common => {
                let name = after.trim_start_matches('@');
                name.starts_with(|c| self.continues_word(c)) && !is_ambiguous()
            }
            _ => self.starts_delimiter(self.position + index),
        }
    }

    /// Reports whether the marks at the position are an operator of PostgreSQL such as
    /// `#>>` or `##`, and not a part of a name such as `#temporary`.
    fn starts_hash_operator(&self, position: usize) -> bool {
        let (before, rest) = self.text.split_at(position);
        // The first mark in a row decides for all of them.
        let is_first = match self.dialect {
            Dialect::Standard => position == self.position || !before.ends_with('#'),
            // A name of SQL Server can end with the mark, so only a mark at the start of a
            // token is an operator.
            Dialect::SqlServer => position == self.position,
            _ => false,
        };
        if !rest.starts_with('#') || !is_first {
            return false;
        }
        let marks = rest.bytes().take(LONGEST_OPERATOR);
        let marks = marks.take_while(|byte| *byte == b'#').count();
        match rest[marks..].chars().next() {
            Some(next) if POSTGRES_OPERATOR.contains(next) => true,
            Some(next) if self.continues_word(next) => false,
            _ => marks > 1,
        }
    }

    fn continues_word(&self, c: char) -> bool {
        c.is_alphanumeric()
            || c == '_'
            || !c.is_ascii() && !c.is_whitespace()
            || c == '$'
            || self.dialect == Dialect::SqlServer && matches!(c, '@' | '#')
            || self.dialect == Dialect::Standard && c == '#'
    }

    /// Reports whether the delimiter that the script set is at the position.
    fn starts_delimiter(&self, position: usize) -> bool {
        let delimiter = self.delimiter.as_deref();
        delimiter.is_some_and(|delimiter| self.text[position..].starts_with(delimiter))
    }

    /// Reports whether a name or a closing mark is directly before the position.
    fn follows_name(&self) -> bool {
        self.text[..self.position].ends_with(|c| self.continues_word(c) || "`\"]".contains(c))
    }
}

/// Removes a word from the start of the line, in any case.
fn strip_word<'a>(line: &'a str, word: &str) -> Option<&'a str> {
    let (start, rest) = line.split_at_checked(word.len())?;
    let ends = rest.is_empty() || rest.starts_with(char::is_whitespace) || rest.starts_with("--");
    (start.eq_ignore_ascii_case(word) && ends).then_some(rest)
}

fn length_while(text: &str, matches: impl Fn(char) -> bool) -> usize {
    text.find(|c| !matches(c)).unwrap_or(text.len())
}

/// Returns the length of a number such as `1_000`, `1.5`, or `2e-3`.
fn decimal_length(text: &str) -> usize {
    let digits =
        |from: usize| from + length_while(&text[from..], |c| c.is_ascii_digit() || c == '_');
    let mut length = digits(0);
    // "1..10" is a range in PL/pgSQL.
    if text[length..].starts_with('.') && !text[length..].starts_with("..") {
        length = digits(length + 1);
    }
    if text[length..].starts_with(['e', 'E']) {
        let sign = usize::from(text[length + 1..].starts_with(['+', '-']));
        let exponent = length + 1 + sign;
        if text[exponent..].starts_with(|c: char| c.is_ascii_digit()) {
            length = digits(exponent);
        }
    }
    length
}

/// Returns the tag at the start of the text, such as `$$` or `$body$`.
fn dollar_tag(text: &str) -> Option<&str> {
    let name = text.strip_prefix('$')?;
    let length = length_while(name, |c| c.is_alphanumeric() || c == '_');
    let is_tag = name[length..].starts_with('$') && !name.starts_with(|c: char| c.is_ascii_digit());
    is_tag.then(|| &text[..length + 2])
}

/// Returns the length of an operator with the rules of PostgreSQL, or 0.
pub(super) fn postgres_operator_length(text: &str) -> usize {
    // The characters of an operator are ASCII, so each length is a valid position.
    let characters = text.bytes().take(LONGEST_OPERATOR);
    let length = characters.take_while(|byte| POSTGRES_OPERATOR.as_bytes().contains(byte));
    let mut operator = &text[..length.count()];
    for comment in ["--", "/*"] {
        operator = operator.split(comment).next().unwrap_or(operator);
    }
    // "a=-1" has a sign after the operator, but "@-" is one operator.
    if !operator.contains(|c| "~!@#%^&|`?".contains(c)) {
        while operator.len() > 1 && operator.ends_with(['+', '-']) {
            operator = &operator[..operator.len() - 1];
        }
    }
    operator.len()
}

#[cfg(test)]
#[path = "lexer_tests.rs"]
mod tests;
