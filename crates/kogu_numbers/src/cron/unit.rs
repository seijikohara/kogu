//! The fields of an expression with their values.

use std::ops::Range;

use kogu_tool::Problem;

use super::dialect::Dialect;

const MONTHS: [&str; 12] = [
    "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
];
const WEEKDAYS: [&str; 7] = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];

/// Returns whether a word is the short name of a month or of a weekday.
pub(super) fn is_name(word: &str) -> bool {
    let mut names = MONTHS.iter().chain(&WEEKDAYS);
    names.any(|name| word.eq_ignore_ascii_case(name))
}

/// The type of a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Unit {
    Second,
    Minute,
    Hour,
    Day,
    Month,
    Weekday,
    Year,
}

impl Unit {
    /// Returns the title of the field in the window.
    pub(super) const fn title(self) -> &'static str {
        match self {
            Self::Second => "Second",
            Self::Minute => "Minute",
            Self::Hour => "Hour",
            Self::Day => "Day of the month",
            Self::Month => "Month",
            Self::Weekday => "Weekday",
            Self::Year => "Year",
        }
    }

    /// Returns the name of the field inside a sentence.
    pub(super) const fn noun(self) -> &'static str {
        match self {
            Self::Second => "second",
            Self::Minute => "minute",
            Self::Hour => "hour",
            Self::Day => "day of the month",
            Self::Month => "month",
            Self::Weekday => "weekday",
            Self::Year => "year",
        }
    }

    /// Returns the lowest and the highest value in the text of an expression.
    pub(super) const fn limits(self, dialect: Dialect) -> (u16, u16) {
        match (self, dialect) {
            (Self::Second | Self::Minute, _) => (0, 59),
            (Self::Hour, _) => (0, 23),
            (Self::Day, _) => (1, 31),
            (Self::Month, _) => (1, 12),
            // 0 and 7 are Sunday.
            (Self::Weekday, Dialect::Unix | Dialect::Seconds) => (0, 7),
            // 1 is Sunday.
            (Self::Weekday, Dialect::Quartz | Dialect::Aws) => (1, 7),
            (Self::Year, Dialect::Aws) => (1970, 2199),
            (Self::Year, _) => (1970, 2099),
        }
    }

    /// Returns the value of a name, such as `MON`.
    fn named(self, text: &str, dialect: Dialect) -> Option<u16> {
        let (names, first): (&[&str], _) = match self {
            Self::Month => (&MONTHS, 1),
            Self::Weekday if dialect.has_specials() => (&WEEKDAYS, 1),
            Self::Weekday => (&WEEKDAYS, 0),
            _ => return None,
        };
        let index = names
            .iter()
            .position(|name| text.eq_ignore_ascii_case(name))?;
        Some(u16::try_from(index).ok()? + first)
    }
}

/// A part of a field: one value, a range, or a range with a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Part {
    pub(super) first: u16,
    pub(super) last: u16,
    pub(super) step: u16,
    /// Whether the text has an asterisk.
    pub(super) is_all: bool,
    /// Whether the text has a step after one value.
    pub(super) is_open: bool,
}

/// A text at a position of the expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Word<'a> {
    pub(super) text: &'a str,
    pub(super) start: usize,
}

impl<'a> Word<'a> {
    pub(super) fn range(self) -> Range<usize> {
        self.start..self.start + self.text.len()
    }

    /// Divides the text at a separator.
    pub(super) fn split(self, separator: char) -> impl Iterator<Item = Word<'a>> {
        let mut start = self.start;
        self.text.split(separator).map(move |text| {
            let word = Word { text, start };
            start += text.len() + separator.len_utf8();
            word
        })
    }

    pub(super) fn problem(self, message: impl Into<String>) -> Problem {
        Problem::new(message).at(self.range())
    }
}

/// Reads a part of a field.
///
/// # Errors
///
/// Returns a problem with the position of the wrong value.
pub(super) fn part(word: Word<'_>, unit: Unit, dialect: Dialect) -> Result<Part, Problem> {
    let noun = unit.noun();
    let (lowest, highest) = unit.limits(dialect);
    let mut sides = word.split('/');
    let (range, step) = (sides.next().unwrap_or(word), sides.next());
    if sides.next().is_some() {
        return Err(word.problem(format!("The {noun} has more than one step.")));
    }
    let step_size = match step {
        None => 1,
        Some(step) => match step.text.parse::<u16>() {
            Ok(size) if (1..=highest).contains(&size) => size,
            _ => {
                return Err(step
                    .problem(format!(
                        "The step {} of the {noun} is not between 1 and {highest}.",
                        step.text
                    ))
                    .hint("Type a number after the slash."));
            }
        },
    };
    let part = |first, last, is_all, is_open| Part {
        first,
        last,
        step: step_size,
        is_all,
        is_open,
    };
    if range.text == "*" {
        // 7 is the second number of Sunday, and a step must not reach it.
        let has_two_sundays = unit == Unit::Weekday && lowest == 0;
        let last = if has_two_sundays { 6 } else { highest };
        return Ok(part(lowest, last, true, false));
    }
    let mut ends = range.split('-');
    let first = value(ends.next().unwrap_or(range), unit, dialect)?;
    let Some(last) = ends.next() else {
        let last = if step.is_some() { highest } else { first };
        return Ok(part(first, last, false, step.is_some()));
    };
    let last = value(last, unit, dialect)?;
    if ends.next().is_some() {
        return Err(range.problem(format!("The range of the {noun} has more than two ends.")));
    }
    if first > last && dialect != Dialect::Quartz {
        return Err(range
            .problem(format!(
                "The range {} of the {noun} ends before its start.",
                range.text
            ))
            .hint("Write two ranges with a comma between them."));
    }
    Ok(part(first, last, false, false))
}

fn value(word: Word<'_>, unit: Unit, dialect: Dialect) -> Result<u16, Problem> {
    let noun = unit.noun();
    if let Some(value) = unit.named(word.text, dialect) {
        return Ok(value);
    }
    let (lowest, highest) = unit.limits(dialect);
    if word.text.is_empty() {
        return Err(word.problem(format!("The {noun} has an empty part.")));
    }
    if !word.text.bytes().all(|c| c.is_ascii_digit()) {
        return Err(word.problem(format!("The text {} is not a {noun}.", word.text)));
    }
    let value = word.text.parse().ok();
    let value = value.filter(|value| (lowest..=highest).contains(value));
    value.ok_or_else(|| {
        word.problem(format!(
            "The {noun} {} is not between {lowest} and {highest}.",
            word.text
        ))
    })
}

impl Part {
    /// Returns the values. A range of Quartz can continue after the highest value.
    pub(super) fn values(self, unit: Unit, dialect: Dialect) -> impl Iterator<Item = u16> {
        let (lowest, highest) = unit.limits(dialect);
        let size = highest - lowest + 1;
        let last = if self.last < self.first {
            self.last + size
        } else {
            self.last
        };
        let values = (self.first..=last).step_by(usize::from(self.step));
        values.map(move |value| if value > highest { value - size } else { value })
    }
}
