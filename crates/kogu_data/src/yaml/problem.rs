//! Explains the errors of the YAML parser.

use std::ops::Range;

use granit_parser::{ErrorKind, ScanError};
use kogu_tool::Problem;

use crate::value::MAX_DEPTH;

/// Returns the problem for an error of the parser.
pub fn problem(error: &ScanError, source: &str) -> Problem {
    let (message, hint) = explain(error.kind());
    let mut start = error.marker().byte_offset().unwrap_or_default();
    if matches!(error.kind(), ErrorKind::TabInPlainScalar) {
        // The parser reports the start of the text, and not the tab.
        let rest = source.get(start..).unwrap_or_default();
        start += rest.find('\t').unwrap_or_default();
    }
    let place = character_at(source, start);
    match message {
        Some(message) => Problem::new(message),
        None => Problem::new(format!("The YAML is not valid here: {}.", error.info())),
    }
    .hint(hint)
    .at(place)
}

/// Returns the bytes of the character at a position. The end of the source has no byte.
fn character_at(source: &str, byte: usize) -> Range<usize> {
    let mut start = byte.min(source.len());
    while !source.is_char_boundary(start) {
        start -= 1;
    }
    let length = source[start..].chars().next().map_or(0, char::len_utf8);
    start..start + length
}

fn explain(kind: &ErrorKind) -> (Option<String>, &'static str) {
    use ErrorKind as E;
    let (message, hint) = match kind {
        E::UnexpectedEofFlowSequence
        | E::UnexpectedEofFlowMapping
        | E::UnexpectedEofImplicitFlowMapping
        | E::UnclosedFlowCollection { .. } => (
            "A bracket has no end.",
            "Close each [ with ] and each { with }.",
        ),
        E::ExpectedFlowMappingSeparator | E::ExpectedFlowSequenceSeparator => (
            "A comma or a closing bracket is missing here.",
            "Separate the entries with commas.",
        ),
        E::MisplacedFlowCollectionEnd | E::MismatchedFlowCollectionEnd { .. } => (
            "The closing bracket does not belong to an open one.",
            "Check the order of the brackets.",
        ),
        E::UnclosedQuotedScalar | E::DocumentIndicatorInQuotedScalar => {
            ("The text in quotes has no end.", "Add the closing quote.")
        }
        E::InvalidTrailingSingleQuotedScalar | E::InvalidTrailingDoubleQuotedScalar => (
            "The line continues after a text in quotes.",
            "Remove the rest of the line, or put all of it into quotes.",
        ),
        E::UnknownQuotedScalarEscape
        | E::InvalidQuotedScalarHexEscape
        | E::InvalidUnicodeEscape
        | E::InvalidLowSurrogateHexEscape
        | E::InvalidLowSurrogate
        | E::MissingLowSurrogate
        | E::UnpairedLowSurrogate => (
            "YAML does not have this escape.",
            "Write \\\\ for a backslash, or use single quotes.",
        ),
        E::TabNotAllowed
        | E::TabInBlockIndentation
        | E::TabInIndentation
        | E::TabAtBlockScalarStart
        | E::TabInPlainScalar => (
            "YAML does not permit a tab at this place.",
            "Replace the tab with spaces.",
        ),
        E::InvalidIndentation
        | E::InvalidBlockScalarIndent
        | E::InvalidQuotedScalarIndent
        | E::InvalidFlowScalarIndent
        | E::ExpectedBlockMappingKey
        | E::ExpectedBlockSequenceEntry => (
            "The line does not have the same indentation as its neighbors.",
            "Start all entries of a map or of a list in the same column.",
        ),
        E::SimpleKeyExpected | E::InvalidSimpleKey => (
            "The line has no colon after its key.",
            "Write a key, a colon, a space, and a value.",
        ),
        E::MappingValueNotAllowed | E::MappingKeyNotAllowed | E::InvalidColonPlacement => (
            "A colon is not permitted here.",
            "Put the text into quotes, or start the key in the same column as the other keys.",
        ),
        E::BlockSequenceEntryNotAllowed | E::BlockEntryInFlowCollection => (
            "A list entry with a dash is not permitted here.",
            "Start the list on a new line.",
        ),
        E::UnknownAnchor => (
            "The alias has no anchor before it.",
            "Add an anchor with the same name, such as &name.",
        ),
        E::UndeclaredTagHandle => (
            "The tag has an unknown prefix.",
            "Declare the prefix with %TAG.",
        ),
        E::UnexpectedCharacter { .. } => (
            "A value cannot start with this character.",
            "Put the text into quotes.",
        ),
        E::RecursionLimitExceeded => {
            let message = format!("The content has more than {MAX_DEPTH} levels.");
            return (Some(message), "Use a part of the content.");
        }
        _ => return (None, "Check the line and the line before it."),
    };
    (Some(message.to_owned()), hint)
}
