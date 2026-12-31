//! Divides a script into statements.

use std::ops::Range;

use super::{
    dialect::Dialect,
    token::{Token, TokenKind},
};

/// The words after `CREATE` or `ALTER` that tell the type of the object. The
/// first word of the list in a statement decides.
const OBJECTS: [&str; 22] = [
    "PROCEDURE",
    "PROC",
    "FUNCTION",
    "TRIGGER",
    "EVENT",
    "RULE",
    "TABLE",
    "VIEW",
    "INDEX",
    "DATABASE",
    "SCHEMA",
    "USER",
    "ROLE",
    "LOGIN",
    "SEQUENCE",
    "TYPE",
    "DOMAIN",
    "EXTENSION",
    "SERVER",
    "TABLESPACE",
    "SYNONYM",
    "POLICY",
];
/// The words after `BEGIN` that start a transaction or a conversation, and not a block.
const BEGIN_WITHOUT_BLOCK: [&str; 11] = [
    "TRAN",
    "TRANSACTION",
    "WORK",
    "ISOLATION",
    "READ",
    "DEFERRED",
    "IMMEDIATE",
    "EXCLUSIVE",
    "DISTRIBUTED",
    "DIALOG",
    "CONVERSATION",
];
/// The words after `END` that close a construct without `BEGIN` or `CASE`.
const END_WITHOUT_BLOCK: [&str; 6] = ["IF", "LOOP", "WHILE", "REPEAT", "FOR", "CONVERSATION"];

/// Divides the tokens of a script into statements. The ranges contain the positions of
/// the tokens without the separators. A part without code gives no statement.
///
/// The body of a function, procedure, trigger, or event belongs to its `CREATE`
/// statement.
pub(super) fn split_tokens(dialect: Dialect, text: &str, tokens: &[Token]) -> Vec<Range<usize>> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut block = Block::new(dialect);
    for (index, token) in tokens.iter().enumerate() {
        let ends = match token.kind {
            TokenKind::Command => true,
            TokenKind::Separator => {
                is_batch_separator(text, token)
                    || !block.is_open()
                        && !next_code(tokens, index).is_some_and(|next| {
                            dialect == Dialect::SqlServer && next.is_word(text, "ELSE")
                        })
            }
            _ => false,
        };
        if ends {
            parts.extend(part(text, tokens, start..index));
            start = index + 1;
            block = Block::new(dialect);
        } else {
            block.read(text, tokens, index);
        }
    }
    parts.extend(part(text, tokens, start..tokens.len()));
    parts
}

/// Returns the statement of the tokens, or `None` if they contain no code.
fn part(text: &str, tokens: &[Token], mut range: Range<usize>) -> Option<Range<usize>> {
    // A comment in the line of the previous separator describes the previous
    // statement.
    while let Some(previous) = range.start.checked_sub(1)
        && range.start < range.end
        && is_plain_comment(text, &tokens[range.start])
        && !text[tokens[previous].range.end..tokens[range.start].range.start].contains('\n')
    {
        range.start += 1;
    }
    let mut tokens = tokens[range.clone()].iter();
    tokens
        .any(|token| token.kind != TokenKind::Comment)
        .then_some(range)
}

/// Reports whether the token is a comment that no server runs.
fn is_plain_comment(text: &str, token: &Token) -> bool {
    let comment = token.text(text);
    token.kind == TokenKind::Comment
        && !["/*!", "/*M!", "*/"]
            .iter()
            .any(|mark| comment.starts_with(mark))
}

fn is_batch_separator(text: &str, token: &Token) -> bool {
    let first = token.text(text).as_bytes()[0];
    token.kind == TokenKind::Separator && first.eq_ignore_ascii_case(&b'G')
}

/// Returns the first token after the index that is not a comment.
fn next_code(tokens: &[Token], index: usize) -> Option<&Token> {
    let after = tokens.get(index + 1..)?;
    after.iter().find(|token| token.kind != TokenKind::Comment)
}

/// The construct around a position, in which a semicolon ends no statement.
struct Block {
    dialect: Dialect,
    /// The statement creates or alters an object. The object is unknown before
    /// the word that tells the type.
    definition: Option<Option<&'static str>>,
    is_first: bool,
    depth: usize,
    /// The statement continues to the end of the batch.
    fills_batch: bool,
}

impl Block {
    fn new(dialect: Dialect) -> Self {
        Self {
            dialect,
            definition: None,
            is_first: true,
            depth: 0,
            fills_batch: false,
        }
    }

    fn is_open(&self) -> bool {
        self.fills_batch || self.depth > 0
    }

    /// Follows the constructs that the token opens and closes.
    fn read(&mut self, text: &str, tokens: &[Token], index: usize) {
        let token = &tokens[index];
        if token.kind == TokenKind::Comment {
            return;
        }
        let is_sql_server = self.dialect == Dialect::SqlServer;
        if self.is_first {
            self.is_first = false;
            let defines =
                token.is_word(text, "CREATE") || is_sql_server && token.is_word(text, "ALTER");
            self.definition = defines.then_some(None);
        } else if self.definition == Some(None) {
            let object = OBJECTS
                .into_iter()
                .find(|object| token.is_word(text, object));
            self.definition = object.map(Some).or(self.definition);
            self.fills_batch |= is_sql_server && self.has_body();
        }
        if self.definition == Some(Some("RULE")) {
            if token.is_operator(text, "(") {
                self.depth += 1;
            } else if token.is_operator(text, ")") {
                self.depth = self.depth.saturating_sub(1);
            }
        }
        if token.kind != TokenKind::Keyword {
            return;
        }
        let next = next_code(tokens, index);
        let next_is = |words: &[&str]| next.is_some_and(|next| next.is_any(text, words));
        if token.is_word(text, "BEGIN") {
            let opens = match self.dialect {
                Dialect::MySql => self.depth > 0 || self.has_body() || next_is(&["NOT"]),
                Dialect::Postgres => next_is(&["ATOMIC"]),
                Dialect::Sqlite => self.has_body(),
                Dialect::Standard | Dialect::SqlServer => {
                    !next_is(&BEGIN_WITHOUT_BLOCK)
                        && next.is_some_and(|next| next.kind != TokenKind::Separator)
                }
            };
            self.depth += usize::from(opens);
        } else if token.is_word(text, "CASE") && self.depth > 0 {
            // "END CASE" has one more "CASE".
            let is_end = index > 0 && tokens[index - 1].is_word(text, "END");
            self.depth += usize::from(!is_end);
        } else if token.is_word(text, "END") && !next_is(&END_WITHOUT_BLOCK) {
            self.depth = self.depth.saturating_sub(1);
        }
    }

    /// Reports whether the statement defines an object with statements in its body.
    fn has_body(&self) -> bool {
        matches!(
            self.definition,
            Some(Some(
                "PROCEDURE" | "PROC" | "FUNCTION" | "TRIGGER" | "EVENT"
            ))
        )
    }
}
