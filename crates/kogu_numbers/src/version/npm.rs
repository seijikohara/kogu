//! The grammar for the ranges of npm.
//!
//! The library ignores a condition that it cannot read, and npm rejects the complete range.
//! Therefore, the tool checks each condition before the library reads the range.

use kogu_tool::Problem;
use nodejs_semver::Range;

use crate::word::Word;

/// The largest number that npm reads. JavaScript cannot count further without gaps.
const LARGEST_NUMBER: &str = "9007199254740991";

/// What a part of a range selects.
#[derive(Debug, PartialEq, Eq)]
enum Selection {
    All,
    Nothing,
    /// A text that the library reads as npm does.
    Some(String),
}

/// Reads a range. `None` means that no version can be in the range.
///
/// # Errors
///
/// Returns a problem with the position of the part that npm does not read.
pub(super) fn read(source: &str) -> Result<Option<Range>, Problem> {
    let whole = Word::trimmed(source);
    if let Some(index) = whole.text.find(',') {
        let start = whole.start + index;
        return Err(Problem::new("The range contains a comma.")
            .hint("npm separates the conditions with spaces. Cargo uses commas.")
            .at(start..start + 1));
    }
    let mut selected = Vec::new();
    let mut has_all = false;
    let mut start = whole.start;
    for text in whole.text.split("||") {
        match alternative(Word { text, start })? {
            Selection::All => has_all = true,
            Selection::Nothing => {}
            Selection::Some(text) => selected.push(text),
        }
        start += text.len() + "||".len();
    }
    if has_all {
        // In npm, the other alternatives have no effect, not even on a pre-release.
        return Ok(Some(Range::any()));
    }
    if selected.is_empty() {
        return Ok(None);
    }
    let range = Range::parse(selected.join(" || "));
    range.map(Some).map_err(|_| unread(whole))
}

/// Reads the conditions between two `||`. A version must fulfill all of them.
fn alternative(source: Word<'_>) -> Result<Selection, Problem> {
    let words = words(source);
    let mut texts = Vec::new();
    let mut is_empty = false;
    for (word, condition) in conditions(source, &words)? {
        match condition.selection() {
            Selection::All => {}
            Selection::Nothing => is_empty = true,
            Selection::Some(text) => {
                // The grammar is correct, so only a large number can be wrong.
                if Range::parse(&text).is_err() {
                    let message = format!("The condition {} has a too large number.", word.text);
                    let hint = format!("Use numbers below {LARGEST_NUMBER}.");
                    return Err(word.problem(message).hint(hint));
                }
                texts.push(text);
            }
        }
    }
    if is_empty {
        return Ok(Selection::Nothing);
    }
    if texts.is_empty() {
        return Ok(Selection::All);
    }
    let text = texts.join(" ");
    // Each condition is correct, so an error means that the conditions exclude each other.
    Ok(match Range::parse(&text) {
        Ok(_) => Selection::Some(text),
        Err(_) => Selection::Nothing,
    })
}

/// Divides a text at its spaces. The result does not contain the builds, because npm
/// ignores them.
fn words(source: Word<'_>) -> Vec<Word<'_>> {
    let mut start = source.start;
    let mut words = Vec::new();
    for part in source.text.split_inclusive(char::is_whitespace) {
        let text = without_build(part.trim_end());
        if !text.is_empty() {
            words.push(Word { text, start });
        }
        start += part.len();
    }
    words
}

fn without_build(mut text: &str) -> &str {
    while let Some((version, build)) = text.rsplit_once('+')
        && build.split('.').all(is_identifier)
    {
        text = version;
    }
    text
}

fn is_identifier(text: &str) -> bool {
    let is_known = |c: u8| c.is_ascii_alphanumeric() || c == b'-';
    !text.is_empty() && text.bytes().all(is_known)
}

/// Reads all conditions with their positions.
fn conditions<'a>(
    source: Word<'a>,
    words: &[Word<'a>],
) -> Result<Vec<(Word<'a>, Condition<'a>)>, Problem> {
    let mut sides = words.split(|word| word.text == "-");
    if let (Some(first), Some(last)) = (sides.next(), sides.next()) {
        let whole = joined(source, words);
        let limits = (limit(first, ">="), limit(last, "<="), sides.next());
        let (Some(first), Some(last), None) = limits else {
            return Err(unread(whole)
                .hint("Write only two versions around a hyphen, such as 1.2.3 - 2.0.0."));
        };
        return Ok(vec![(whole, first), (whole, last)]);
    }
    let mut conditions = Vec::new();
    let mut rest = words;
    while !rest.is_empty() {
        let (operator, version, count) = divide(rest);
        let word = joined(source, &rest[..count]);
        // npm ignores a number after an `x` only for `^` and `~`, and next to a hyphen.
        let condition = Condition::read(operator, version)
            .filter(|condition| matches!(operator, "^" | "~") || !condition.has_late_number)
            .ok_or_else(|| unread(word))?;
        conditions.push((word, condition));
        rest = &rest[count..];
    }
    Ok(conditions)
}

/// Reads the version at one side of a hyphen.
fn limit<'a>(words: &[Word<'a>], operator: &'static str) -> Option<Condition<'a>> {
    if words.is_empty() {
        return None;
    }
    let (sign, version, count) = divide(words);
    // npm permits an equals sign only before an incomplete version.
    let condition = Condition::read(sign, version)?;
    let has_sign = !(sign.is_empty() || sign == "=" && condition.numbers.len() < 3);
    (count == words.len() && !has_sign).then_some(Condition {
        operator,
        ..condition
    })
}

/// Returns the operator and the version at the start of the words, and the number of
/// their words. Spaces can be after the operator.
fn divide<'a>(words: &[Word<'a>]) -> (&'static str, &'a str, usize) {
    const OPERATORS: [(&str, &str); 8] = [
        ("~>", "~"),
        ("~", "~"),
        ("^", "^"),
        (">=", ">="),
        ("<=", "<="),
        (">", ">"),
        ("<", "<"),
        ("=", "="),
    ];
    let text = |index: usize| words.get(index).map(|word| word.text);
    let first = text(0).unwrap_or_default();
    let found = OPERATORS
        .iter()
        .find_map(|(sign, operator)| Some((*operator, first.strip_prefix(sign)?)));
    let (operator, version) = found.unwrap_or(("", first));
    let Some(next) = text(1).filter(|_| version.is_empty()) else {
        return (operator, version, 1);
    };
    // The spaces can also divide the operators `>=`, `<=`, and `~>`.
    match (first, next.strip_prefix('='), next.strip_prefix('>')) {
        (">", Some(version), _) => (">=", version, 2),
        ("<", Some(version), _) => ("<=", version, 2),
        ("~", _, Some("")) => ("~", text(2).unwrap_or_default(), words.len().min(3)),
        ("~", _, Some(version)) => ("~", version, 2),
        _ => (operator, next, 2),
    }
}

/// A comparison with a version, such as `>=1.2`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Condition<'a> {
    operator: &'static str,
    /// The numbers before the first `x` or `*`. A complete version has 3 numbers.
    numbers: Vec<&'a str>,
    /// The part after the hyphen, or an empty text.
    pre_release: &'a str,
    /// Whether a number is after an `x` or a `*`, as in `1.x.3`.
    has_late_number: bool,
}

impl<'a> Condition<'a> {
    fn read(operator: &'static str, version: &'a str) -> Option<Self> {
        let text = version.trim_start_matches(['v', '=']);
        let prefix = &version[..version.len() - text.len()];
        let (main, pre_release) = match text.split_once('-') {
            Some((main, pre_release)) => (main, Some(pre_release)),
            None => (text, None),
        };
        let parts: Vec<_> = main.split('.').collect();
        let is_wild = |part: &&str| matches!(*part, "x" | "X" | "*");
        let is_known = parts.iter().all(|part| is_wild(part) || is_number(part));
        if !is_known || parts.len() > 3 || (pre_release.is_some() && parts.len() < 3) {
            return None;
        }
        let is_valid = |part: &str| {
            let has_digits_only = part.bytes().all(|c| c.is_ascii_digit());
            is_identifier(part) && (!has_digits_only || is_number(part))
        };
        if !pre_release.is_none_or(|text| text.split('.').all(is_valid)) {
            return None;
        }
        let numbers: Vec<_> = parts
            .iter()
            .copied()
            .take_while(|part| !is_wild(part))
            .collect();
        let is_complete = numbers.len() == 3;
        let is_loose = matches!(operator, "^" | "~");
        if is_complete && !is_loose && !matches!(prefix, "" | "v") {
            return None;
        }
        Some(Self {
            operator,
            has_late_number: parts[numbers.len()..].iter().any(|part| !is_wild(part)),
            numbers,
            pre_release: pre_release.filter(|_| is_complete).unwrap_or_default(),
        })
    }

    fn selection(&self) -> Selection {
        let operator = self.operator;
        let is_zero = self.numbers.iter().all(|number| *number == "0");
        if self.numbers.is_empty() {
            return match operator {
                "<" | ">" => Selection::Nothing,
                _ => Selection::All,
            };
        }
        if operator == ">=" && is_zero && self.pre_release.is_empty() {
            return Selection::All;
        }
        let numbers = self.numbers.join(".");
        Selection::Some(match self.pre_release {
            "" => format!("{operator}{numbers}"),
            pre_release => format!("{operator}{numbers}-{pre_release}"),
        })
    }
}

/// Returns whether a text is a number without a zero at its start.
fn is_number(text: &str) -> bool {
    let is_number = !text.is_empty() && text.bytes().all(|c| c.is_ascii_digit());
    is_number && (text == "0" || !text.starts_with('0'))
}

/// Returns the part of a source with several words.
fn joined<'a>(source: Word<'a>, words: &[Word<'a>]) -> Word<'a> {
    let start = words.first().map_or(source.start, |word| word.start);
    let end = words.last().map_or(start, |word| word.range().end);
    Word {
        text: &source.text[start - source.start..end - source.start],
        start,
    }
}

fn unread(word: Word<'_>) -> Problem {
    word.problem(format!(
        "The text {} is not a range that npm knows.",
        word.text
    ))
    .hint("Type a range such as ^1.2.3, ~1.2, or 1.x || >=3.")
}
