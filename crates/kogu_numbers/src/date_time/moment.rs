//! Reads a time from a text.

use jiff::{Span, Timestamp, ZonedDateTime, civil::Time, tz::TimeZone};
use kogu_tool::Problem;

use super::civil;
use crate::{clock::Clock, word::Word, zone};

/// The most digits of a Unix time in seconds. The limit is in the year 5138.
const SECOND_DIGITS: usize = 11;
/// The most digits of a Unix time in milliseconds.
const MILLISECOND_DIGITS: usize = 14;
/// The most digits of a Unix time in microseconds. A longer one is in nanoseconds.
const MICROSECOND_DIGITS: usize = 17;

/// The years in which 8 or 14 digits are a date. The same digits as a Unix time are in
/// 1970, or after the year 2500.
const COMPACT_YEARS: std::ops::RangeInclusive<i16> = 1900..=2199;

const LEAP_SECOND: &str = "The second 60 is a leap second. Unix time has no leap seconds, so \
                           the result uses the second 59.";

/// A time that a text contains.
#[derive(Debug)]
pub(super) struct Moment {
    pub(super) time: ZonedDateTime,
    /// A sentence about the way the tool read the text.
    pub(super) reading: Option<String>,
    /// Sentences that the user must read.
    pub(super) cautions: Vec<String>,
}

impl Moment {
    fn new(time: ZonedDateTime) -> Self {
        Self {
            time,
            reading: None,
            cautions: Vec::new(),
        }
    }
}

/// Reads a time. A text without a time zone uses `zone`. The result is in `zone`.
///
/// # Errors
///
/// Returns a problem if the text is no time.
pub(super) fn read(text: &str, zone: &TimeZone, clock: &Clock) -> Result<Moment, Problem> {
    let word = Word::trimmed(text);
    let place = word.range();
    let mut text: String = word.text.chars().map(narrow).collect();
    let without_leap_second = without_leap_second(&text);
    let has_leap_second = without_leap_second.is_some();
    if let Some(changed) = without_leap_second {
        text = changed;
    }
    let result = if let Some(result) = number(&text, zone) {
        result
    } else if let Some(result) = relative(&text, zone, clock) {
        result
    } else {
        on_the_calendar(&text, zone)
    };
    let mut moment = result.map_err(|problem| problem.at(place))?;
    if has_leap_second {
        moment.cautions.push(LEAP_SECOND.to_owned());
    }
    Ok(moment)
}

/// Changes the second 60 of a clock to the second 59. `None` means that the text has no
/// such second.
fn without_leap_second(text: &str) -> Option<String> {
    let number = |text: &str, highest: u8| -> Option<usize> {
        let start = text.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        let is_valid = text[start..]
            .parse::<u8>()
            .is_ok_and(|number| number <= highest);
        is_valid.then_some(start)
    };
    text.match_indices("60").find_map(|(index, second)| {
        let (before, after) = (&text[..index], &text[index + second.len()..]);
        if after.starts_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        if let Some(minutes) = before.strip_suffix([':', '分']) {
            let hours = &minutes[..number(minutes, 59)?];
            let start = number(hours.strip_suffix([':', '時'])?, 23)?;
            // An offset can also have seconds.
            if hours[..start].ends_with(['+', '-']) {
                return None;
            }
        } else {
            // The form of ISO 8601 without colons.
            let (rest, digits) = before.split_at_checked(before.len().checked_sub(4)?)?;
            let (hours, minutes) = digits.split_at_checked(2)?;
            let is_clock = number(hours, 23) == Some(0) && number(minutes, 59) == Some(0);
            if !is_clock || !rest.ends_with(['T', 't']) {
                return None;
            }
        }
        Some(format!("{before}59{after}"))
    })
}

/// Returns the ASCII form of a wide digit or of a wide separator.
fn narrow(character: char) -> char {
    match character {
        '０'..='９' | '：' | '／' | '．' | '－' => {
            char::from_u32(u32::from(character) - 0xFEE0).unwrap_or(character)
        }
        '\u{3000}' => ' ',
        _ => character,
    }
}

fn on_the_calendar(text: &str, zone: &TimeZone) -> Result<Moment, Problem> {
    // The bracket contains the name of a time zone. Only the library compares it with
    // the offset.
    if text.ends_with(']')
        && text.parse::<ZonedDateTime>().is_err()
        && text.parse::<jiff::civil::DateTime>().is_ok()
        && text.parse::<Timestamp>().is_ok()
    {
        return Err(Problem::new(
            "The offset and the time zone in the text contradict each other.",
        )
        .hint("Remove the offset or the name of the time zone."));
    }
    let Some(civil) = civil::read(text)? else {
        return Err(unknown(text));
    };
    let source = civil.zone.as_ref().unwrap_or(zone);
    let (time, caution) = zone::place(civil.date.to_datetime(civil.time), source)?;
    let mut moment = Moment::new(time.with_time_zone(zone.clone()));
    moment.cautions.extend(civil.caution);
    moment.cautions.extend(caution);
    Ok(moment)
}

fn unknown(text: &str) -> Problem {
    let parts: Vec<_> = text.split(['/', '-', '.']).collect();
    let is_number = |part: &&str| part.starts_with(|c: char| c.is_ascii_digit());
    if parts.len() == 3 && parts.iter().all(is_number) && parts[0].len() <= 2 {
        return Problem::new("The order of the day and the month is not clear.")
            .hint("Start with the year, such as 2026-12-31.");
    }
    Problem::new("The text is not a date or a time that the tool knows.")
        .hint("Type a time such as 2026-12-31 10:00, a Unix time, or in 3 hours.")
}

/// Reads a Unix time, or a date without separators.
fn number(text: &str, zone: &TimeZone) -> Option<Result<Moment, Problem>> {
    let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, "0"));
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|c| c.is_ascii_digit());
    if !is_number(whole) || !is_number(fraction) {
        return None;
    }
    if let Some(moment) = compact(text, zone) {
        return Some(moment);
    }
    let units = [
        (SECOND_DIGITS, "seconds", 9),
        (MILLISECOND_DIGITS, "milliseconds", 6),
        (MICROSECOND_DIGITS, "microseconds", 3),
        (usize::MAX, "nanoseconds", 0),
    ];
    let (_, unit, zeros) = *units.iter().find(|(most, ..)| whole.len() <= *most)?;
    let nanoseconds = format!("{whole}{fraction:0<zeros$.zeros$}").parse::<i128>();
    let time = nanoseconds.ok().and_then(|nanoseconds| {
        let is_negative = text.starts_with('-');
        let nanoseconds = if is_negative {
            -nanoseconds
        } else {
            nanoseconds
        };
        Timestamp::from_nanosecond(nanoseconds).ok()
    });
    let Some(time) = time else {
        return Some(Err(zone::out_of_range()));
    };
    let mut moment = Moment::new(time.to_zoned_datetime(zone.clone()));
    moment.reading = Some(format!("The number is a Unix time in {unit}."));
    Some(Ok(moment))
}

/// Reads `20261231` and `20261231100000`.
fn compact(text: &str, zone: &TimeZone) -> Option<Result<Moment, Problem>> {
    if !matches!(text.len(), 8 | 14) || !text.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let part = |start: usize, end: usize| text.get(start..end)?.parse::<i8>().ok();
    let year = text[..4].parse().ok()?;
    if !COMPACT_YEARS.contains(&year) {
        return None;
    }
    let date = civil::date(year, part(4, 6)?, part(6, 8)?).ok()?;
    let mut leap_second = None;
    let time = if text.len() == 8 {
        Time::midnight()
    } else {
        let mut second = part(12, 14)?;
        if second == 60 {
            second = 59;
            leap_second = Some(LEAP_SECOND.to_owned());
        }
        Time::new(part(8, 10)?, part(10, 12)?, second, 0).ok()?
    };
    let moment = zone::place(date.to_datetime(time), zone).map(|(time, caution)| Moment {
        time,
        reading: Some("The digits are a date, and not a Unix time.".to_owned()),
        cautions: caution.into_iter().chain(leap_second).collect(),
    });
    Some(moment)
}

/// Reads a time that depends on the present time.
fn relative(text: &str, zone: &TimeZone, clock: &Clock) -> Option<Result<Moment, Problem>> {
    let now = clock.now.to_zoned_datetime(zone.clone());
    let text = text.to_lowercase();
    if text == "now" {
        return Some(Ok(Moment::new(now)));
    }
    let (word, rest) = text.split_once(' ').unwrap_or((&text, ""));
    let days = match word {
        "yesterday" => Some(-1),
        "today" => Some(0),
        "tomorrow" => Some(1),
        _ => None,
    };
    if let Some(days) = days {
        let date = now.date().checked_add(Span::new().days(days)).ok()?;
        let time = match civil::time(rest) {
            Ok(time) => time?,
            Err(problem) => return Some(Err(problem)),
        };
        let placed = zone::place(date.to_datetime(time), zone);
        return Some(placed.map(|(time, caution)| Moment {
            cautions: caution.into_iter().collect(),
            ..Moment::new(time)
        }));
    }
    let (amount, is_past) = if let Some(amount) = text.strip_prefix("in ") {
        (amount, false)
    } else if let Some(amount) = text.strip_suffix(" ago") {
        (amount, true)
    } else if let Some(amount) = text.strip_suffix(" from now") {
        (amount, false)
    } else if text.starts_with(['+', '-']) {
        (text.as_str(), false)
    } else {
        return None;
    };
    let amount = span(amount)?;
    let amount = if is_past { -amount } else { amount };
    Some(zone::add(&now, amount).map(|(time, cautions)| Moment {
        cautions,
        ..Moment::new(time)
    }))
}

/// Reads a duration, such as `2 weeks 3 days`, `an hour`, `-90 minutes`, or `P1M`.
pub(super) fn span(text: &str) -> Option<Span> {
    let words = text.split_whitespace().filter(|word| *word != "and");
    let words = words.map(|word| {
        if matches!(word, "a" | "an") {
            "1"
        } else {
            word
        }
    });
    let text = words.collect::<Vec<_>>().join(" ");
    text.parse().ok()
}
