//! The two engines for regular expressions.

use std::{ops::Range, time::Instant};

use fancy_regex::{CompileError, ParseError, RegexInput, RuntimeError};
use kogu_tool::{Control, Problem, format};
use regex_syntax::ast;

use super::pattern::Flags;

/// The largest number of steps for the search at one place.
const STEPS_LIMIT: usize = 1_000_000;
/// The lowest limit of the steps for a long text.
const STEPS_MINIMUM: usize = 20_000;
/// The largest product of the steps and the bytes of the text. One step can read the
/// complete text, so a long text permits fewer steps.
const STEP_BYTES: usize = 20_000_000_000;
/// The longest text for the engine with backtracking, in bytes.
pub const BACKTRACKING_TEXT_LIMIT: usize = 2_000_000;
/// The largest number of matches. More matches need much memory.
const MATCHES_LIMIT: usize = 1_000_000;
/// The number of rounds between two checks for the time and for a canceled run.
const CHECK_INTERVAL: usize = 256;

/// The type of an engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    /// The engine of `fancy-regex`. It supports look-around and references.
    Backtracking,
    /// The engine of `regex`. The time grows only with the length of the text.
    Linear,
}

/// Why a search stopped before the end of the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stop {
    /// The search needed too many steps at a place of the text.
    Steps { place: usize, limit: usize },
    /// The search needed too much time. The value is the place of the next search.
    Time(usize),
    /// The text has more matches than the limit.
    Count(usize),
}

/// The places of the groups in one match. The first one is the complete match.
pub type Groups = Vec<Option<Range<usize>>>;

/// The matches in a text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub matches: Vec<Groups>,
    pub stop: Option<Stop>,
}

enum Matcher {
    /// A pattern for the linear engine. The engine with backtracking has other rules for
    /// empty matches.
    Linear(regex::Regex, Engine),
    /// A pattern that only `fancy-regex` can read.
    Backtracking {
        regex: fancy_regex::Regex,
        steps: usize,
    },
}

/// A pattern that an engine accepted.
pub struct Compiled {
    matcher: Matcher,
    /// The name of each group. The first one is the complete match.
    pub names: Vec<Option<String>>,
}

/// Compiles a pattern for a text with a length in bytes.
///
/// # Errors
///
/// Returns a problem with a place in the pattern if the engine does not accept it.
pub fn compile(
    pattern: &str,
    flags: Flags,
    engine: Engine,
    text_length: usize,
) -> Result<Compiled, Problem> {
    let linear = regex::RegexBuilder::new(pattern)
        .case_insensitive(flags.ignores_case)
        .multi_line(flags.is_multiline)
        .dot_matches_new_line(flags.dot_matches_newline)
        .ignore_whitespace(flags.ignores_whitespace)
        .build();
    // For a pattern without its own syntax, `fancy-regex` also uses the linear engine.
    let is_linear = engine == Engine::Linear || !has_possessive(pattern);
    let linear_error = match linear {
        Ok(regex) if is_linear => {
            let names = regex.capture_names().map(|name| name.map(str::to_owned));
            return Ok(Compiled {
                names: names.collect(),
                matcher: Matcher::Linear(regex, engine),
            });
        }
        Ok(_) => None,
        Err(error) => Some(error),
    };
    if matches!(linear_error, Some(regex::Error::CompiledTooBig(_))) {
        return Err(Problem::new("The pattern needs too much memory.")
            .hint("Use smaller numbers of repetitions, or fewer Unicode sets."));
    }
    let steps = (STEP_BYTES / text_length.max(1)).clamp(STEPS_MINIMUM, STEPS_LIMIT);
    let backtracking = fancy_regex::RegexBuilder::new(pattern)
        .case_insensitive(flags.ignores_case)
        .multi_line(flags.is_multiline)
        .dot_matches_new_line(flags.dot_matches_newline)
        .ignore_whitespace(flags.ignores_whitespace)
        .backtrack_limit(steps)
        // The search at each place needs the option for `\G`.
        .allow_input_assertion_overrides(true)
        // A pattern with calls of its own groups can grow without a limit.
        .max_prog_size(STEPS_MINIMUM)
        .build();
    match (backtracking, engine) {
        (Ok(regex), Engine::Backtracking) => {
            let names = regex.capture_names().map(|name| name.map(str::to_owned));
            Ok(Compiled {
                names: names.collect(),
                matcher: Matcher::Backtracking { regex, steps },
            })
        }
        (Ok(_), Engine::Linear) => Err(unsupported(pattern, flags)),
        (Err(error), _) => Err(wrong(pattern, flags, &error)),
    }
}

/// Returns whether a pattern can contain a repetition such as `a++`. The linear engine
/// reads its last `+` as one more repetition.
fn has_possessive(pattern: &str) -> bool {
    let mut pairs = pattern.as_bytes().windows(2);
    pairs.any(|pair| matches!(pair, [b'*' | b'+' | b'?' | b'}', b'+']))
}

impl Compiled {
    /// Finds all matches up to the deadline.
    ///
    /// # Errors
    ///
    /// Returns a problem only if the user canceled the run.
    pub fn find(&self, text: &str, deadline: Instant, control: &Control) -> Result<Found, Problem> {
        match &self.matcher {
            Matcher::Linear(regex, engine) => find_linear(regex, *engine, text, deadline, control),
            Matcher::Backtracking { regex, steps } => {
                find_backtracking(regex, *steps, text, deadline, control)
            }
        }
    }
}

fn find_linear(
    regex: &regex::Regex,
    engine: Engine,
    text: &str,
    deadline: Instant,
    control: &Control,
) -> Result<Found, Problem> {
    let mut found = Found::default();
    let mut place = 0;
    let mut last_end = None;
    while place <= text.len()
        && let Some(captures) = regex.captures_at(text, place)
    {
        let range = captures.get_match().range();
        place = if range.is_empty() {
            after(text, range.end)
        } else {
            range.end
        };
        // Rust, Go, and RE2 do not find an empty match directly after a match. Other
        // languages find it.
        if engine == Engine::Linear && range.is_empty() && last_end == Some(range.end) {
            continue;
        }
        last_end = Some(range.end);
        let groups = captures
            .iter()
            .map(|group| group.map(|group| group.range()));
        found.matches.push(groups.collect());
        if found.matches.len() % CHECK_INTERVAL == 1 {
            control.check()?;
            if Instant::now() >= deadline {
                found.stop = Some(Stop::Time(range.end));
                break;
            }
        }
        if found.matches.len() >= MATCHES_LIMIT {
            found.stop = Some(Stop::Count(range.end));
            break;
        }
    }
    Ok(found)
}

/// Starts a separate search at each place of the text. The engine has no limit for the
/// time, so the function checks the time between two searches.
fn find_backtracking(
    regex: &fancy_regex::Regex,
    steps: usize,
    text: &str,
    deadline: Instant,
    control: &Control,
) -> Result<Found, Problem> {
    let mut found = Found::default();
    let mut place = 0;
    let mut last_end = None;
    let mut round = 0_usize;
    while place <= text.len() {
        // One search can need a long time, so the time counts in each round.
        if round.is_multiple_of(CHECK_INTERVAL) {
            control.check()?;
        }
        round += 1;
        if Instant::now() >= deadline {
            found.stop = Some(Stop::Time(place));
            break;
        }
        let is_continued = place == last_end.unwrap_or(0);
        let input = RegexInput::new(text)
            .from_pos(place)
            .anchored(true)
            .continue_from_previous_match_end(is_continued);
        let next = after(text, place);
        let captures = match regex.find_input(input.clone()) {
            Ok(None) => {
                place = next;
                continue;
            }
            Ok(Some(_)) => regex.captures_input(input),
            Err(error) => Err(error),
        };
        match captures {
            Ok(Some(captures)) => {
                let mut groups: Groups = captures
                    .iter()
                    .map(|group| group.map(|group| group.range()))
                    .collect();
                let range = groups.first().cloned().flatten().unwrap_or(place..place);
                // `\K` in a look-ahead can put the start after the end.
                let range = range.start.min(range.end)..range.end;
                if let Some(first) = groups.first_mut() {
                    *first = Some(range.clone());
                }
                found.matches.push(groups);
                last_end = Some(range.end);
                place = if range.is_empty() || range.end <= place {
                    after(text, place.max(range.end))
                } else {
                    range.end
                };
            }
            Ok(None) => place = next,
            Err(fancy_regex::Error::RuntimeError(RuntimeError::InnerError(_))) => place = next,
            Err(_) => {
                let limit = steps;
                found.stop = Some(Stop::Steps { place, limit });
                break;
            }
        }
        if found.matches.len() >= MATCHES_LIMIT {
            found.stop = Some(Stop::Count(place));
            break;
        }
    }
    Ok(found)
}

/// Returns the place after the character at a place. After the last character, the result
/// is larger than the length of the text.
fn after(text: &str, place: usize) -> usize {
    place + text[place..].chars().next().map_or(1, char::len_utf8)
}

/// An error of the parser for the linear engine.
struct SyntaxError {
    message: String,
    hint: &'static str,
    place: Range<usize>,
    /// Whether another engine can accept the part.
    is_unsupported: bool,
}

/// Returns the error of the parser for the linear engine.
fn syntax_error(pattern: &str, flags: Flags) -> Option<SyntaxError> {
    let error = regex_syntax::ParserBuilder::new()
        .case_insensitive(flags.ignores_case)
        .multi_line(flags.is_multiline)
        .dot_matches_new_line(flags.dot_matches_newline)
        .ignore_whitespace(flags.ignores_whitespace)
        .build()
        .parse(pattern)
        .err()?;
    let place = |span: &ast::Span| match span.start.offset..span.end.offset {
        // The error is about the next character.
        place if place.is_empty() => kogu_tool::place::character(pattern, place.start),
        place => place,
    };
    match &error {
        regex_syntax::Error::Parse(error) => {
            let place = place(error.span());
            let source = pattern.get(place.clone()).unwrap_or_default();
            let (message, hint, is_unsupported) = parse_message(error.kind(), source);
            Some(SyntaxError {
                message,
                hint,
                place,
                is_unsupported,
            })
        }
        regex_syntax::Error::Translate(error) => {
            use regex_syntax::hir::ErrorKind;

            let place = place(error.span());
            let source = pattern.get(place.clone()).unwrap_or_default();
            let message = match error.kind() {
                ErrorKind::UnicodePropertyNotFound | ErrorKind::UnicodePropertyValueNotFound => {
                    format!("Unicode has no property {source}.")
                }
                _ => format!("The engine cannot use {source} with Unicode text."),
            };
            Some(SyntaxError {
                message,
                hint: "Use a name such as \\p{L} for letters or \\p{Greek} for a script.",
                place,
                is_unsupported: false,
            })
        }
        _ => None,
    }
}

/// Returns the message, the next step, and whether another engine can accept the part.
fn parse_message(kind: &ast::ErrorKind, source: &str) -> (String, &'static str, bool) {
    use ast::ErrorKind;

    let known = |message: &str, hint| (message.to_owned(), hint, false);
    match kind {
        ErrorKind::ClassUnclosed => known(
            "The set of characters has no closing bracket.",
            "Add ] at the end of the set, or write \\[ for the character.",
        ),
        ErrorKind::ClassRangeInvalid => known(
            &format!("The range {source} ends before its start."),
            "Swap the two characters.",
        ),
        ErrorKind::ClassRangeLiteral => known(
            &format!("The range cannot contain {source}."),
            "Write \\- for a hyphen in the set.",
        ),
        ErrorKind::GroupUnclosed => known(
            "The group has no closing parenthesis.",
            "Add ) at the end of the group, or write \\( for the character.",
        ),
        ErrorKind::GroupUnopened => known(
            "The closing parenthesis has no group.",
            "Remove the parenthesis, or write \\) for the character.",
        ),
        ErrorKind::GroupNameDuplicate { .. } => known(
            &format!("The pattern has two groups with the name {source}."),
            "Use a different name for each group.",
        ),
        ErrorKind::GroupNameEmpty => known("The group has an empty name.", "Type a name."),
        ErrorKind::GroupNameInvalid => known(
            &format!("The name of a group cannot contain {source}."),
            "Use letters, digits, and underscores.",
        ),
        ErrorKind::GroupNameUnexpectedEof => {
            known("The name of the group has no end.", "Add > after the name.")
        }
        ErrorKind::RepetitionMissing => known(
            "The repetition has no character before it.",
            "Type a character before the sign, or write a \\ to match the sign.",
        ),
        ErrorKind::RepetitionCountInvalid => known(
            &format!("The repetition {source} has a lowest number above its highest number."),
            "Swap the two numbers.",
        ),
        ErrorKind::RepetitionCountDecimalEmpty | ErrorKind::DecimalEmpty => known(
            "The repetition has no number.",
            "Type a number, or write \\{ for the character.",
        ),
        ErrorKind::RepetitionCountUnclosed => known(
            "The repetition has no closing brace.",
            "Add }, or write \\{ for the character.",
        ),
        ErrorKind::DecimalInvalid => known(
            &format!("The number {source} is too large."),
            "Use a smaller number.",
        ),
        ErrorKind::EscapeUnexpectedEof => known(
            "The pattern ends with a backslash.",
            "Write \\\\ for the character.",
        ),
        ErrorKind::EscapeHexEmpty
        | ErrorKind::EscapeHexInvalid
        | ErrorKind::EscapeHexInvalidDigit => known(
            &format!("The escape has the wrong character number {source}."),
            "Use hexadecimal digits, such as \\x{3042}.",
        ),
        ErrorKind::NestLimitExceeded(_) => known(
            "The pattern has too many nested groups.",
            "Remove some of the groups.",
        ),
        ErrorKind::UnsupportedLookAround => {
            let name = match source {
                "(?=" => "look-ahead",
                "(?!" => "negative look-ahead",
                "(?<=" => "look-behind",
                _ => "negative look-behind",
            };
            (format!("{name} {source}"), "", true)
        }
        ErrorKind::UnsupportedBackreference => (format!("references such as {source}"), "", true),
        _ => (source.to_owned(), "", true),
    }
}

/// Returns the problem for a pattern that only the engine with backtracking accepts.
fn unsupported(pattern: &str, flags: Flags) -> Problem {
    let error = syntax_error(pattern, flags);
    let name = error.as_ref().map(|error| error.message.as_str());
    let name = name.unwrap_or("a part of the pattern");
    let problem = Problem::new(format!("The linear time engine does not support {name}."))
        .hint("Select the engine Backtracking.");
    match error {
        Some(error) => problem.at(error.place),
        None => problem,
    }
}

/// Returns the problem for a pattern that no engine accepts.
fn wrong(pattern: &str, flags: Flags, error: &fancy_regex::Error) -> Problem {
    if let Some(error) = syntax_error(pattern, flags)
        && !error.is_unsupported
    {
        return Problem::new(error.message).hint(error.hint).at(error.place);
    }
    match error {
        fancy_regex::Error::ParseError(place, error) => {
            let start = pattern.floor_char_boundary(*place);
            let place = kogu_tool::place::character(pattern, start);
            Problem::new(fancy_message(error)).at(place)
        }
        fancy_regex::Error::CompileError(error) => compile_problem(error),
        _ => Problem::new("The engine cannot use the pattern."),
    }
}

fn fancy_message(error: &ParseError) -> String {
    match error {
        ParseError::UnclosedOpenParen => "The group has no closing parenthesis.".to_owned(),
        ParseError::InvalidRepeat => "The repetition has no valid number.".to_owned(),
        ParseError::RecursionExceeded => "The pattern has too many nested groups.".to_owned(),
        ParseError::TrailingBackslash => "The pattern ends with a backslash.".to_owned(),
        ParseError::InvalidEscape(escape) => {
            format!("The escape {escape} does not exist.")
        }
        ParseError::UnclosedUnicodeName => "The Unicode property has no closing brace.".to_owned(),
        ParseError::InvalidHex | ParseError::InvalidCodepointValue => {
            "The escape has a wrong character number.".to_owned()
        }
        ParseError::InvalidClass => "The set of characters has no valid end.".to_owned(),
        ParseError::UnknownFlag(flag) => format!("The group start {flag} does not exist."),
        ParseError::InvalidBackref => "The reference names no group.".to_owned(),
        ParseError::TargetNotRepeatable => {
            "The repetition follows a part without a character.".to_owned()
        }
        ParseError::InvalidGroupName => "The name of the group is not valid.".to_owned(),
        ParseError::InvalidGroupNameBackref(name) => {
            format!("The pattern has no group \"{name}\".")
        }
        _ => "The pattern is not complete at the marked place.".to_owned(),
    }
}

fn compile_problem(error: &CompileError) -> Problem {
    match error {
        CompileError::InvalidBackref(group) => {
            Problem::new(format!("The pattern has no group {group}."))
        }
        CompileError::InvalidGroupNameBackref(name)
        | CompileError::SubroutineCallTargetNotFound(name, _) => {
            Problem::new(format!("The pattern has no group \"{name}\"."))
        }
        CompileError::LookBehindNotConst
        | CompileError::VariableLookBehindRequiresFeature
        | CompileError::DfaBuildError(..) => {
            Problem::new("The look-behind contains a part that the engine cannot read backwards.")
                .hint("Use a look-behind with a fixed length.")
        }
        CompileError::LeftRecursiveSubroutineCall(_) | CompileError::NeverEndingRecursion => {
            Problem::new("A group calls itself without an end.")
        }
        CompileError::PatternTooComplex | CompileError::InnerError(_) => {
            let limit = format::number(STEPS_MINIMUM as u64);
            Problem::new("The pattern is too complex for the engine.").hint(format!(
                "Use fewer repetitions. The engine permits {limit} instructions."
            ))
        }
        CompileError::FeatureNotYetSupported(name) => {
            Problem::new(format!("The engine does not support {name}."))
        }
        _ => Problem::new("The engine cannot use the pattern."),
    }
}
