//! Dates and times on the clock and on the calendar.

use std::str::FromStr;

use jiff::{
    civil::{Date, ISOWeekDate, Time, Weekday},
    fmt::temporal::Pieces,
    tz::TimeZone,
};
use kogu_tool::Problem;

use super::era;
use crate::zone;

const MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];
/// The weekdays from Monday.
const WEEKDAYS: [&str; 7] = [
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];
/// The words between a date and a time.
const FILLERS: [&str; 4] = ["at", "on", "of", "the"];

/// A date and a time that a text contains.
#[derive(Debug)]
pub(super) struct Civil {
    pub(super) date: Date,
    pub(super) time: Time,
    /// The time zone in the text.
    pub(super) zone: Option<TimeZone>,
    /// A sentence about a contradiction in the text.
    pub(super) caution: Option<String>,
}

impl Civil {
    pub(super) fn new(date: Date, time: Time) -> Self {
        Self {
            date,
            time,
            zone: None,
            caution: None,
        }
    }
}

/// Reads a date with an optional time and an optional time zone. `None` means that the
/// text has no known form.
///
/// # Errors
///
/// Returns a problem if the date or the time does not exist.
pub(super) fn read(text: &str) -> Result<Option<Civil>, Problem> {
    if let Some(civil) = iso(text) {
        return Ok(Some(civil));
    }
    // The last word can be a time zone after a space, such as `UTC` or `+0900`.
    let last = text.rsplit_once(char::is_whitespace);
    let last = last.and_then(|(rest, word)| Some((rest.trim_end(), zone_word(word)?)));
    if let Some((rest, zone)) = last
        && let Some(civil) = without_zone(rest)?
    {
        return Ok(Some(Civil {
            zone: Some(zone),
            ..civil
        }));
    }
    match without_zone(text)? {
        Some(civil) => Ok(Some(civil)),
        None => words(text),
    }
}

fn zone_word(word: &str) -> Option<TimeZone> {
    let named = || word.contains('/').then(|| TimeZone::get(word).ok())?;
    zone::short(word).or_else(named)
}

/// Reads ISO 8601 and its extension in RFC 9557.
fn iso(text: &str) -> Option<Civil> {
    if let Ok(week) = text.parse::<ISOWeekDate>() {
        return Some(Civil::new(week.date(), Time::midnight()));
    }
    let pieces = Pieces::parse(text).ok()?;
    let zone = match pieces.to_numeric_offset() {
        Some(offset) => Some(TimeZone::fixed(offset)),
        None => pieces.to_time_zone().ok()?,
    };
    Some(Civil {
        zone,
        ..Civil::new(pieces.date(), pieces.time().unwrap_or(Time::midnight()))
    })
}

fn without_zone(text: &str) -> Result<Option<Civil>, Problem> {
    if let Some(civil) = iso(text) {
        return Ok(Some(civil));
    }
    if let Some(civil) = era::read(text)? {
        return Ok(Some(civil));
    }
    let numbers = || {
        let (year, rest) = number(text, 4).filter(|(_, rest)| text.len() - rest.len() == 4)?;
        let separator = rest.chars().next().filter(|c| "-/.".contains(*c))?;
        let (month, rest) = number(&rest[1..], 2)?;
        let (day, rest) = number(rest.strip_prefix(separator)?, 2)?;
        let rest = match rest.strip_prefix(['T', 't']) {
            Some(rest) => rest,
            None if rest.is_empty() || rest.starts_with(' ') => rest,
            None => return None,
        };
        Some((year, month, day, rest))
    };
    let Some((year, month, day, rest)) = numbers() else {
        return Ok(None);
    };
    let date = date(year, month, day)?;
    Ok(time(rest)?.map(|time| Civil::new(date, time)))
}

/// Reads a date with the name of the month. The parts can have any order.
fn words(text: &str) -> Result<Option<Civil>, Problem> {
    // JavaScript adds the name of the time zone in parentheses.
    let text = match text.rfind('(') {
        Some(start) if text.ends_with(')') => &text[..start],
        _ => text,
    };
    let (mut year, mut month, mut day) = (None, None, None);
    let (mut weekday, mut clock, mut zone) = (None, String::new(), None);
    let words = text.split(|c: char| c.is_whitespace() || c == ',');
    // A hyphen separates the parts of `31-Dec-2026`, and it starts an offset.
    let words = words.flat_map(|word| {
        let is_date = word.contains('-') && word.contains(|c: char| c.is_ascii_lowercase());
        word.split(move |c| is_date && c == '-')
    });
    for word in words.filter(|word| !word.is_empty()) {
        let lower = word.to_ascii_lowercase();
        let digits = lower.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        let ending = &lower[digits.len()..];
        if FILLERS.contains(&lower.as_str()) {
            continue;
        } else if let Some(index) = named(&lower, &MONTHS).filter(|_| month.is_none()) {
            month = i8::try_from(index + 1).ok();
        } else if let Some(index) = named(&lower, &WEEKDAYS).filter(|_| weekday.is_none()) {
            weekday = Some(index);
        } else if digits.contains(':') || matches!(ending, "am" | "pm") {
            clock.push_str(&lower);
        } else if let Some(found) = zone_word(word).filter(|_| zone.is_none()) {
            zone = Some(found);
        } else if digits.len() == 4 && ending.is_empty() && year.is_none() {
            year = digits.parse().ok();
        } else if matches!(ending, "" | "st" | "nd" | "rd" | "th")
            && matches!(digits.len(), 1..=2)
            && day.is_none()
        {
            day = digits.parse().ok();
        } else {
            return Ok(None);
        }
    }
    let (Some(year), Some(month), Some(day)) = (year, month, day) else {
        return Ok(None);
    };
    let date = date(year, month, day)?;
    let Some(time) = time(&clock)? else {
        return Ok(None);
    };
    let real = weekday_index(date.weekday());
    let wrong = weekday.filter(|weekday| *weekday != real);
    let caution = wrong.map(|_| {
        format!(
            "{} is a {}. The result ignores the weekday in the text.",
            crate::clock::date(date),
            weekday_name(date.weekday())
        )
    });
    Ok(Some(Civil {
        date,
        time,
        zone,
        caution,
    }))
}

/// Returns the position of a complete name, or of a name with at least 3 letters.
fn named(word: &str, names: &[&str]) -> Option<usize> {
    let word = word.trim_end_matches('.');
    if word.len() < 3 {
        return None;
    }
    names.iter().position(|name| name.starts_with(word))
}

fn weekday_index(weekday: Weekday) -> usize {
    usize::try_from(weekday.to_monday_zero_offset()).unwrap_or_default()
}

/// Returns the English name of a weekday.
pub(crate) fn weekday_name(weekday: Weekday) -> &'static str {
    match weekday {
        Weekday::Monday => "Monday",
        Weekday::Tuesday => "Tuesday",
        Weekday::Wednesday => "Wednesday",
        Weekday::Thursday => "Thursday",
        Weekday::Friday => "Friday",
        Weekday::Saturday => "Saturday",
        Weekday::Sunday => "Sunday",
    }
}

/// Reads a number at the start of a text, and returns the text after it.
pub(super) fn number<T: FromStr>(text: &str, most: usize) -> Option<(T, &str)> {
    let length = text.bytes().take_while(u8::is_ascii_digit).count();
    if length > most {
        return None;
    }
    Some((text[..length].parse().ok()?, &text[length..]))
}

/// Creates a date.
///
/// # Errors
///
/// Returns a problem if the date does not exist.
pub(super) fn date(year: i16, month: i8, day: i8) -> Result<Date, Problem> {
    Date::new(year, month, day).map_err(|_| {
        Problem::new(format!(
            "The date {year:04}-{month:02}-{day:02} does not exist."
        ))
        .hint("Check the month and the day.")
    })
}

/// Reads a time, such as `10:00`, `10:00:30.5`, `9am`, `10時30分`, or `午後3時`. An empty
/// text is the start of the day. `None` means that the text is no time.
///
/// # Errors
///
/// Returns a problem if the time does not exist.
pub(super) fn time(text: &str) -> Result<Option<Time>, Problem> {
    let text = text.trim();
    let clock = text.to_ascii_lowercase();
    let clock = clock.strip_prefix("at ").unwrap_or(&clock).trim();
    if clock.is_empty() {
        return Ok(Some(Time::midnight()));
    }
    let halves = [("午前", false), ("午後", true)];
    let mut half = halves
        .iter()
        .find_map(|(name, is_late)| Some((clock.strip_prefix(name)?, *is_late)));
    if half.is_none() {
        let halves = [("am", false), ("pm", true), ("a.m.", false), ("p.m.", true)];
        half = halves
            .iter()
            .find_map(|(name, is_late)| Some((clock.strip_suffix(name)?, *is_late)));
    }
    let digits = half.map_or(clock, |(digits, _)| digits).trim();
    let Some((hour, minute, second)) = clock_parts(digits, half.is_some()) else {
        return Ok(None);
    };
    let hour = match half {
        Some((_, is_late)) if (0..=12).contains(&hour) => hour % 12 + if is_late { 12 } else { 0 },
        Some(_) => i8::MAX,
        None => hour,
    };
    let (second, fraction) = second.split_once(['.', ',']).unwrap_or((second, ""));
    let nanosecond = format!("{fraction:0<9.9}").parse();
    let time = match (second.parse(), nanosecond) {
        (Ok(second), Ok(nanosecond)) => Time::new(hour, minute, second, nanosecond).ok(),
        _ => return Ok(None),
    };
    let missing = || {
        Problem::new(format!("The time {text} does not exist."))
            .hint("Use hours from 0 to 23, and minutes and seconds from 0 to 59.")
    };
    time.map(Some).ok_or_else(missing)
}

/// Returns the hour, the minute, and the text of the second. Only a time with `am` or
/// with `時` can have no minute.
fn clock_parts(text: &str, has_half: bool) -> Option<(i8, i8, &str)> {
    let (hour, rest) = number(text, 2)?;
    if let Some(rest) = rest.strip_prefix('時') {
        if rest.is_empty() {
            return Some((hour, 0, "0"));
        }
        let (minute, rest) = number(rest, 2)?;
        let rest = rest.strip_prefix('分')?;
        let second = if rest.is_empty() {
            "0"
        } else {
            rest.strip_suffix('秒')?
        };
        return Some((hour, minute, second));
    }
    if rest.is_empty() && has_half {
        return Some((hour, 0, "0"));
    }
    let (minute, rest) = number(rest.strip_prefix(':')?, 2)?;
    let second = if rest.is_empty() {
        "0"
    } else {
        rest.strip_prefix(':')?
    };
    Some((hour, minute, second))
}
