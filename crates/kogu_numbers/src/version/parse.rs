//! Reads versions, and names the wrong part of a text.

use kogu_tool::{Problem, format};
use semver::Version;

use crate::word::Word;

/// Reads a version. A `v` or an equals sign can be in front of it.
///
/// # Errors
///
/// Returns a problem with the position of the wrong part.
pub(super) fn read(source: &str) -> Result<Version, Problem> {
    let whole = without_prefix(Word::trimmed(source));
    Version::parse(whole.text).map_err(|_| diagnose(whole))
}

fn without_prefix(whole: Word<'_>) -> Word<'_> {
    let rest = whole.text.trim_start_matches('=').trim_start();
    let rest = rest.strip_prefix(['v', 'V']).unwrap_or(rest);
    Word {
        text: rest,
        start: whole.start + whole.text.len() - rest.len(),
    }
}

/// Returns the first difference from the rules of SemVer 2.0.0.
fn diagnose(whole: Word<'_>) -> Problem {
    let (version, build) = divide(whole, '+');
    let (numbers, pre_release) = divide(version, '-');
    let parts: Vec<_> = numbers.split('.').collect();
    for part in &parts {
        if let Some(problem) = wrong_number(*part) {
            return problem;
        }
    }
    if parts.len() != 3 {
        let count = format::count(parts.len(), "number");
        let hint = if parts.len() < 3 {
            "Write the major, the minor, and the patch version, such as 1.2.0."
        } else {
            "Write the additional number after a hyphen or after a plus sign."
        };
        return numbers
            .problem(format!("The version has {count}, and SemVer needs 3."))
            .hint(hint);
    }
    let identifiers = [(pre_release, "pre-release"), (build, "build")];
    for (identifiers, name) in identifiers {
        for part in identifiers.iter().flat_map(|word| word.split('.')) {
            if let Some(problem) = wrong_identifier(part, name) {
                return problem;
            }
        }
    }
    whole
        .problem("The text is not a semantic version.")
        .hint("Type a version such as 1.2.3 or 1.2.3-rc.1.")
}

/// Divides a text at the first separator.
fn divide(word: Word<'_>, separator: char) -> (Word<'_>, Option<Word<'_>>) {
    match word.text.split_once(separator) {
        None => (word, None),
        Some((first, second)) => (
            Word {
                text: first,
                ..word
            },
            Some(Word {
                text: second,
                start: word.start + first.len() + separator.len_utf8(),
            }),
        ),
    }
}

fn is_number(text: &str) -> bool {
    text.bytes().all(|c| c.is_ascii_digit())
}

fn has_zero(text: &str) -> bool {
    text.len() > 1 && text.starts_with('0') && is_number(text)
}

fn leading_zero(part: Word<'_>) -> Problem {
    let number = part.text.trim_start_matches('0');
    let number = if number.is_empty() { "0" } else { number };
    part.problem(format!("The number {} starts with a zero.", part.text))
        .hint(format!("Write {number}."))
}

fn wrong_number(part: Word<'_>) -> Option<Problem> {
    if part.text.is_empty() {
        let problem = part.problem("The version has an empty part.");
        return Some(problem.hint("Write a number between the points."));
    }
    if !is_number(part.text) {
        let problem = part.problem(format!("The text {} is not a number.", part.text));
        return Some(problem.hint("Type a version such as 1.2.3 or 1.2.3-rc.1."));
    }
    if has_zero(part.text) {
        return Some(leading_zero(part));
    }
    part.text.parse::<u64>().is_err().then(|| {
        part.problem(format!(
            "The number {} is larger than {}.",
            part.text,
            u64::MAX
        ))
        .hint("Use a smaller number.")
    })
}

fn wrong_identifier(part: Word<'_>, name: &str) -> Option<Problem> {
    if part.text.is_empty() {
        let problem = part.problem(format!("The {name} has an empty part."));
        return Some(problem.hint("Remove the additional point or sign."));
    }
    let is_known = |c: char| c.is_ascii_alphanumeric() || c == '-';
    if let Some(wrong) = part.text.chars().find(|c| !is_known(*c)) {
        let problem = part.problem(format!("The {name} contains the character {wrong}."));
        return Some(problem.hint("Use only letters, digits, hyphens, and points."));
    }
    // A build can have a number with a zero at its start.
    (name == "pre-release" && has_zero(part.text)).then(|| leading_zero(part))
}
