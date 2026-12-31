//! Reads cron expressions.

use jiff::Span;
use kogu_tool::{Problem, format};

use super::{
    dialect::{self, Dialect},
    unit::{Part, Unit, part},
};
use crate::word::Word;

/// The short names of common expressions.
const MACROS: &[(&str, &str)] = &[
    ("@yearly", "0 0 1 1 *"),
    ("@annually", "0 0 1 1 *"),
    ("@monthly", "0 0 1 * *"),
    ("@weekly", "0 0 * * 0"),
    ("@daily", "0 0 * * *"),
    ("@midnight", "0 0 * * *"),
    ("@hourly", "0 * * * *"),
];
const REBOOT: &str = "@reboot";
const EVERY: &str = "@every ";
/// The longest expression. A line of a crontab can also contain a long command.
const LENGTH_LIMIT: usize = 10_000;
/// The longest interval, in seconds. The limit keeps 10 runs inside the calendar.
const INTERVAL_LIMIT: i64 = 100 * 366 * 24 * 3600;

/// The days that depend on the length or on the weekdays of a month.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Special {
    /// The day with a distance before the last day.
    BeforeLast(u16),
    /// The last day from Monday to Friday.
    LastWorkday,
    /// The day from Monday to Friday nearest to a day.
    Nearest(u16),
    /// The last day with a weekday.
    LastOf(u16),
    /// The day with a weekday, and its number in the month.
    Nth(u16, u16),
}

/// A field with its values.
#[derive(Clone, Debug)]
pub(super) struct Entry {
    pub(super) unit: Unit,
    pub(super) text: String,
    pub(super) parts: Vec<Part>,
    pub(super) specials: Vec<Special>,
    /// All values in their order. A weekday counts from 0 for Sunday.
    pub(super) values: Vec<u16>,
}

impl Entry {
    /// Returns whether the field permits each value.
    pub(super) fn is_any(&self) -> bool {
        matches!(self.text.as_str(), "*" | "?" | "*/1")
    }

    pub(super) fn contains(&self, value: u16) -> bool {
        self.values.binary_search(&value).is_ok()
    }

    /// Returns the only part of the field.
    pub(super) fn single(&self) -> Option<Part> {
        match (self.parts.as_slice(), self.specials.as_slice()) {
            ([part], []) => Some(*part),
            _ => None,
        }
    }
}

/// An expression with fields.
#[derive(Clone, Debug)]
pub(super) struct Schedule {
    pub(super) dialect: Dialect,
    pub(super) entries: Vec<Entry>,
}

impl Schedule {
    pub(super) fn entry(&self, unit: Unit) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.unit == unit)
    }

    /// Returns the values of a field. An expression without a second runs at second 0.
    pub(super) fn values(&self, unit: Unit) -> &[u16] {
        self.entry(unit).map_or(&[0], |entry| &entry.values)
    }
}

/// What an expression means.
#[derive(Clone, Debug)]
pub(super) enum Plan {
    /// A run after each start of the computer.
    Startup,
    /// A run after each interval, in seconds.
    Interval(i64),
    /// Runs at the times that match the fields.
    Schedule(Schedule),
}

/// An expression, and the parts around it.
#[derive(Clone, Debug)]
pub(super) struct Expression {
    pub(super) dialect: Dialect,
    pub(super) plan: Plan,
    /// The expression with the same meaning as a short name.
    pub(super) long_form: Option<&'static str>,
    /// The command in a line of a crontab.
    pub(super) command: Option<String>,
}

impl Expression {
    fn new(dialect: Dialect, plan: Plan) -> Self {
        Self {
            dialect,
            plan,
            long_form: None,
            command: None,
        }
    }
}

/// Reads an expression. The tool detects the form if `selected` is `None`.
///
/// # Errors
///
/// Returns a problem with the position of the wrong part.
pub(super) fn read(text: &str, selected: Option<Dialect>) -> Result<Expression, Problem> {
    let mut whole = Word::trimmed(text);
    if whole.text.len() > LENGTH_LIMIT {
        return Err(whole
            .problem(format!(
                "The expression has more than {} characters.",
                format::number(LENGTH_LIMIT as u64)
            ))
            .hint("Use a shorter expression."));
    }
    for quote in ['"', '\'', '`'] {
        let inner = whole.text.strip_prefix(quote);
        if let Some(inner) = inner.and_then(|inner| inner.strip_suffix(quote)) {
            whole = Word {
                text: inner,
                start: whole.start + 1,
            };
        }
    }
    if whole.text.starts_with('@') {
        return short_name(whole, selected);
    }
    let lower = whole.text.to_ascii_lowercase();
    for name in ["cron(", "rate("] {
        if !lower.starts_with(name) {
            continue;
        }
        if selected.is_some_and(|selected| selected != Dialect::Aws) {
            return Err(whole
                .problem(format!("Only AWS uses {name}…)."))
                .hint("Select the format AWS."));
        }
        let Some(inner) = whole.text[name.len()..].strip_suffix(')') else {
            return Err(whole
                .problem("The expression has no closing parenthesis.")
                .hint("Add ) at the end."));
        };
        let inner = Word {
            text: inner,
            start: whole.start + name.len(),
        };
        return if name == "rate(" {
            rate(inner)
        } else {
            fields(inner, Some(Dialect::Aws))
        };
    }
    fields(whole, selected)
}

fn short_name(word: Word<'_>, selected: Option<Dialect>) -> Result<Expression, Problem> {
    let dialect = selected.unwrap_or(Dialect::Unix);
    if dialect.has_specials() {
        return Err(word
            .problem(format!(
                "{} does not accept names that start with @.",
                dialect.choice().label
            ))
            .hint("Select the format Unix."));
    }
    let name = word.text.to_ascii_lowercase();
    if name == REBOOT {
        return Ok(Expression::new(dialect, Plan::Startup));
    }
    if let Some(interval) = name.strip_prefix(EVERY) {
        let span = interval.trim().parse::<Span>().ok();
        let seconds = span.and_then(|span| span.total(jiff::Unit::Second).ok());
        let seconds = seconds.filter(|seconds| (1.0..=INTERVAL_LIMIT as f64).contains(seconds));
        let Some(seconds) = seconds else {
            return Err(word
                .problem(format!("The text {} is not an interval.", interval.trim()))
                .hint("Type an interval of at least 1 second, such as 1h30m."));
        };
        return Ok(Expression::new(dialect, Plan::Interval(seconds as i64)));
    }
    let found = MACROS.iter().find(|(known, _)| *known == name);
    let Some((_, long)) = found else {
        return Err(word
            .problem(format!("Cron does not know the name {}.", word.text))
            .hint("Use a name such as @daily, @hourly, or @weekly."));
    };
    let expression = read(long, Some(Dialect::Unix))?;
    Ok(Expression {
        long_form: Some(long),
        ..expression
    })
}

/// Reads the interval in `rate(…)`.
fn rate(word: Word<'_>) -> Result<Expression, Problem> {
    let wrong = |message: String| {
        word.problem(message)
            .hint("Type a rate such as rate(5 minutes).")
    };
    let mut parts = word.text.split_whitespace();
    let (Some(amount), Some(unit), None) = (parts.next(), parts.next(), parts.next()) else {
        return Err(wrong("The rate needs a number and a unit.".to_owned()));
    };
    let size = match unit.strip_suffix('s').unwrap_or(unit) {
        "minute" => 60,
        "hour" => 3600,
        "day" => 24 * 3600,
        _ => {
            return Err(wrong(format!(
                "The unit {unit} is not minutes, hours, or days."
            )));
        }
    };
    let amount_value = amount.parse::<i64>().ok();
    let seconds = amount_value.and_then(|amount| amount.checked_mul(size));
    let seconds = seconds.filter(|seconds| (1..=INTERVAL_LIMIT).contains(seconds));
    let Some(seconds) = seconds else {
        return Err(wrong(format!(
            "The number {amount} is not a possible rate."
        )));
    };
    if (amount_value == Some(1)) == unit.ends_with('s') {
        let correct = if amount_value == Some(1) {
            "AWS needs a unit without an s after the number 1."
        } else {
            "AWS needs a unit with an s after a number above 1."
        };
        return Err(wrong(correct.to_owned()));
    }
    Ok(Expression::new(Dialect::Aws, Plan::Interval(seconds)))
}

fn words(whole: Word<'_>) -> Vec<Word<'_>> {
    let mut start = whole.start;
    let pieces = whole.text.split_inclusive(char::is_whitespace);
    let words = pieces.map(|piece| {
        let word = Word {
            text: piece.trim_end(),
            start,
        };
        start += piece.len();
        word
    });
    words.filter(|word| !word.text.is_empty()).collect()
}

fn fields(whole: Word<'_>, selected: Option<Dialect>) -> Result<Expression, Problem> {
    let words = words(whole);
    let dialect = selected.unwrap_or_else(|| Dialect::detect(&words));
    let units = dialect.units();
    let has_command = dialect == Dialect::Unix
        && words.len() > units.len()
        && !dialect::is_field(words[units.len()].text);
    let is_complete = words.len() == units.len()
        || has_command
        || dialect == Dialect::Quartz && words.len() + 1 == units.len();
    if !is_complete {
        let name = dialect.choice().label;
        let message = match selected {
            None => format!(
                "The expression has {} fields, and cron needs 5 to 7 fields.",
                words.len()
            ),
            Some(_) => format!(
                "The expression has {} fields, and the format {name} needs {}.",
                words.len(),
                if dialect == Dialect::Quartz {
                    "6 or 7".to_owned()
                } else {
                    units.len().to_string()
                }
            ),
        };
        return Err(whole
            .problem(message)
            .hint("Separate the fields with a space."));
    }
    let mut entries = Vec::new();
    for (unit, word) in units.iter().zip(&words) {
        entries.push(entry(*word, *unit, dialect)?);
    }
    let schedule = Schedule { dialect, entries };
    if dialect.has_specials() {
        check_question_mark(&schedule, whole)?;
    }
    let command = has_command.then(|| {
        let start = words[units.len()].start - whole.start;
        whole.text[start..].to_owned()
    });
    Ok(Expression {
        command,
        ..Expression::new(dialect, Plan::Schedule(schedule))
    })
}

fn check_question_mark(schedule: &Schedule, whole: Word<'_>) -> Result<(), Problem> {
    let days = [Unit::Day, Unit::Weekday].map(|unit| schedule.entry(unit));
    let marks = days
        .iter()
        .flatten()
        .filter(|entry| entry.text == "?")
        .count();
    if marks == 1 {
        return Ok(());
    }
    let name = schedule.dialect.choice().label;
    Err(whole
        .problem(format!(
            "{name} needs a question mark in one of the two fields for days."
        ))
        .hint("Replace the day of the month or the weekday with ?."))
}

fn entry(word: Word<'_>, unit: Unit, dialect: Dialect) -> Result<Entry, Problem> {
    let mut entry = Entry {
        unit,
        text: word.text.to_owned(),
        parts: Vec::new(),
        specials: Vec::new(),
        values: Vec::new(),
    };
    let is_day = matches!(unit, Unit::Day | Unit::Weekday);
    if word.text == "?" && is_day {
        let all = Word { text: "*", ..word };
        entry.parts.push(part(all, unit, dialect)?);
    } else {
        for item in word.split(',') {
            let special = if is_day { special(item, unit)? } else { None };
            // The letter alone is Saturday.
            let is_saturday = unit == Unit::Weekday && item.text == "L";
            match special {
                _ if is_saturday && dialect.has_specials() => {
                    let day = Word { text: "7", ..item };
                    entry.parts.push(part(day, unit, dialect)?);
                }
                None if !is_saturday => entry.parts.push(part(item, unit, dialect)?),
                _ if !dialect.has_specials() => {
                    return Err(item
                        .problem("Only Quartz and AWS understand L, W, and #.")
                        .hint("Select the format Quartz or AWS."));
                }
                special => entry.specials.extend(special),
            }
        }
    }
    let values = entry.parts.iter();
    entry.values = values
        .flat_map(|part| part.values(unit, dialect))
        .map(|value| weekday(value, unit, dialect))
        .collect();
    entry.values.sort_unstable();
    entry.values.dedup();
    Ok(entry)
}

/// Returns a weekday with 0 for Sunday. Other values do not change.
pub(super) fn weekday(value: u16, unit: Unit, dialect: Dialect) -> u16 {
    match unit {
        Unit::Weekday if dialect.has_specials() => value - 1,
        Unit::Weekday => value % 7,
        _ => value,
    }
}

/// Reads a day with `L`, `W`, or `#`.
fn special(word: Word<'_>, unit: Unit) -> Result<Option<Special>, Problem> {
    let text = word.text;
    // The letters and the weekdays have the meaning of Quartz.
    let number = |text: &str, start| {
        let word = Word { text, start };
        let part = part(word, unit, Dialect::Quartz)?;
        if part.first == part.last {
            Ok(part.first)
        } else {
            Err(word.problem("The text needs one day before the letter."))
        }
    };
    let last = text.strip_suffix(['L', 'l']);
    Ok(match (unit, last) {
        (Unit::Day, Some("")) => Some(Special::BeforeLast(0)),
        (Unit::Day, _) if text.eq_ignore_ascii_case("LW") => Some(Special::LastWorkday),
        (Unit::Day, _) if text.starts_with("L-") => {
            Some(Special::BeforeLast(number(&text[2..], word.start + 2)?))
        }
        (Unit::Day, _) => match text.strip_suffix(['W', 'w']) {
            Some(day) => Some(Special::Nearest(number(day, word.start)?)),
            None => None,
        },
        (_, Some(day)) if !day.is_empty() => Some(Special::LastOf(number(day, word.start)? - 1)),
        (_, None) => match text.split_once('#') {
            None => None,
            Some((day, index)) => {
                let day = number(day, word.start)? - 1;
                let index = index.parse().ok().filter(|index| (1..=5).contains(index));
                let wrong = || word.problem("The number after # is not between 1 and 5.");
                Some(Special::Nth(day, index.ok_or_else(wrong)?))
            }
        },
        _ => None,
    })
}
