//! The results of the modes.

use jiff::{Span, Unit, ZonedDateTime, civil::Date, fmt::rfc2822};
use kogu_tool::{Cell, Column, Control, Fact, Problem, Report, Table, Tone, format};

use super::{
    civil::weekday_name,
    era,
    moment::{self, Moment},
};
use crate::{clock::Clock, word::Word, zone};

/// The cities of an empty list.
const CITIES: &str = "America/Los_Angeles\nAmerica/New_York\nEurope/London\nEurope/Berlin\n\
                      Asia/Kolkata\nAsia/Singapore\nAsia/Tokyo\nAustralia/Sydney";
/// The most lines in the list of the time zones. The database has about 600 names.
const ZONE_LIMIT: usize = 1000;
const NANOSECONDS: i128 = 1_000_000_000;

/// The fraction of a second appears only if it is not zero.
fn local(time: &ZonedDateTime) -> String {
    time.strftime("%Y-%m-%d %H:%M:%S%.f").to_string()
}

fn with_notes(moment: &Moment) -> Report {
    let mut report = Report::new();
    for caution in &moment.cautions {
        report = report.note(Tone::Caution, caution);
    }
    match &moment.reading {
        Some(reading) => report.note(Tone::Plain, reading),
        None => report,
    }
}

/// Returns all forms of a time.
pub(super) fn describe(moment: &Moment, clock: &Clock) -> Report {
    let time = &moment.time;
    let instant = time.timestamp();
    let utc = instant.to_zoned_datetime(jiff::tz::TimeZone::UTC);
    let offset = zone::offset(time.offset().seconds());
    let nanoseconds = instant.as_nanosecond();
    let unix =
        |name: &str, divisor: i128| Fact::new(name, nanoseconds.div_euclid(divisor).to_string());
    let mut forms = vec![
        Fact::new(
            "ISO 8601",
            time.strftime("%Y-%m-%dT%H:%M:%S%.f%:z").to_string(),
        ),
        Fact::new("ISO 8601 in UTC", instant.to_string()),
    ];
    // RFC 2822 and HTTP have no negative years.
    if let Ok(text) = rfc2822::to_string(time) {
        forms.push(Fact::new("RFC 2822", text));
    }
    if let Ok(text) = rfc2822::DateTimePrinter::new().timestamp_to_rfc9110_string(&instant) {
        forms.push(Fact::new("HTTP date", text));
    }
    let week = time.iso_week_date();
    let weekday = week.weekday();
    let week = format!(
        "{:04}-W{:02}-{}",
        week.year(),
        week.week(),
        weekday.to_monday_one_offset()
    );
    let mut calendar = vec![
        Fact::new("Weekday", weekday_name(weekday)),
        Fact::new("Day of the year", time.day_of_year().to_string())
            .note(format!("of {}", time.days_in_year())),
        Fact::new("ISO week", week),
    ];
    if let Some((long, short)) = era::write(time.date()) {
        calendar.push(Fact::new("Japanese era", long).note(short));
    }
    with_notes(moment)
        .facts(
            "Time",
            vec![
                Fact::new("Local time", format!("{} {offset}", local(time)))
                    .note(zone::name(time.time_zone())),
                Fact::new("UTC", local(&utc)),
                Fact::new("From now", clock.distance(instant)),
            ],
        )
        .facts(
            "Unix time",
            vec![
                unix("Unix seconds", NANOSECONDS),
                unix("Unix milliseconds", NANOSECONDS / 1000),
                unix("Unix microseconds", 1000),
                unix("Unix nanoseconds", 1),
            ],
        )
        .facts("Formats", forms)
        .facts("Calendar", calendar)
}

/// Adds a duration to a time.
///
/// # Errors
///
/// Returns a problem if the text is no duration, or if the result is out of range.
pub(super) fn add(mut start: Moment, amount: &str) -> Result<Moment, Problem> {
    let place = amount.len() - amount.trim_start().len()..amount.trim_end().len();
    let Some(span) = moment::span(&amount.to_lowercase()).or_else(|| moment::span(amount)) else {
        return Err(Problem::new("The text is not a duration.")
            .hint("Type a duration such as 2 weeks 3 days, 90 minutes, or P1M.")
            .at(place));
    };
    let (time, cautions) = zone::add(&start.time, span).map_err(|problem| problem.at(place))?;
    let months = Span::new()
        .try_years(span.get_years())
        .and_then(|months| months.try_months(span.get_months()));
    let moved = months.and_then(|months| start.time.date().checked_add(months));
    if moved.is_ok_and(|moved| moved.day() != start.time.day()) {
        start.cautions.push(format!(
            "The month of the result has no day {}, so the calculation uses the last day of \
             the month.",
            start.time.day()
        ));
    }
    start.cautions.extend(cautions);
    Ok(Moment {
        time,
        reading: None,
        ..start
    })
}

/// Compares two times.
///
/// # Errors
///
/// Returns a problem if the library cannot calculate the difference.
pub(super) fn difference(start: &Moment, end: &Moment) -> Result<Report, Problem> {
    let mut report = Report::new();
    for caution in start.cautions.iter().chain(&end.cautions) {
        report = report.note(Tone::Caution, caution);
    }
    let (first, last) = if start.time <= end.time {
        (&start.time, &end.time)
    } else {
        report = report.note(Tone::Caution, "The end is before the start.");
        (&end.time, &start.time)
    };
    let failed = |_| zone::out_of_range();
    let parts = first.until((Unit::Year, last)).map_err(failed)?;
    let days = first.until((Unit::Day, last)).map_err(failed)?;
    let days = days.total((Unit::Day, first)).map_err(failed)?;
    let seconds = first.duration_until(last).as_secs_f64();
    let total = |name: &str, value: f64| Fact::new(name, decimal(value));
    Ok(report
        .facts(
            "Difference",
            vec![
                Fact::new("Difference", words(&parts)),
                Fact::new("Weekdays", weekdays(first.date(), last.date()).to_string())
                    .note("Monday to Friday, without the last day"),
            ],
        )
        .facts(
            "Totals",
            vec![
                total("Days", days),
                total("Hours", seconds / 3600.0),
                total("Minutes", seconds / 60.0),
                total("Seconds", seconds),
            ],
        )
        .facts(
            "Times",
            vec![
                Fact::new("Start", local(&start.time)).note(weekday_name(start.time.weekday())),
                Fact::new("End", local(&end.time)).note(weekday_name(end.time.weekday())),
            ],
        ))
}

/// Returns a number with at most 3 digits after the point.
fn decimal(value: f64) -> String {
    let text = format!("{value:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Returns a duration with all of its units, such as `1 day 2 hours`.
fn words(span: &Span) -> String {
    let fraction = decimal(
        span.get_seconds() as f64
            + span.get_milliseconds() as f64 / 1e3
            + span.get_microseconds() as f64 / 1e6
            + span.get_nanoseconds() as f64 / 1e9,
    );
    let units = [
        (i64::from(span.get_years()), "year"),
        (i64::from(span.get_months()), "month"),
        (i64::from(span.get_days()), "day"),
        (i64::from(span.get_hours()), "hour"),
        (span.get_minutes(), "minute"),
    ];
    let mut parts: Vec<_> = units
        .iter()
        .filter(|(amount, _)| *amount != 0)
        .map(|(amount, noun)| format::count(usize::try_from(*amount).unwrap_or_default(), noun))
        .collect();
    if fraction != "0" || parts.is_empty() {
        let ending = if fraction == "1" { "" } else { "s" };
        parts.push(format!("{fraction} second{ending}"));
    }
    parts.join(" ")
}

/// Returns the number of days from Monday to Friday. The last day does not count.
fn weekdays(first: Date, last: Date) -> i64 {
    let days = first.duration_until(last).as_hours() / 24;
    let start = i64::from(first.weekday().to_monday_zero_offset());
    let rest = (0..days % 7).filter(|day| (start + day) % 7 < 5).count();
    days / 7 * 5 + i64::try_from(rest).unwrap_or_default()
}

/// Shows a time in several time zones.
///
/// # Errors
///
/// Returns a problem with the wrong line of the list.
pub(super) fn zones(
    moment: &Moment,
    list: &str,
    clock: &Clock,
    control: &Control,
) -> Result<Report, Problem> {
    let list = if list.trim().is_empty() { CITIES } else { list };
    let here = moment.time.offset().seconds();
    let mut rows = Vec::new();
    let mut start = 0;
    for line in list.split_inclusive('\n') {
        control.check()?;
        let word = Word::trimmed(line);
        let name = word.text;
        let place = start + word.start;
        start += line.len();
        if name.is_empty() {
            continue;
        }
        if rows.len() == ZONE_LIMIT {
            let limit = format::number(ZONE_LIMIT as u64);
            return Err(
                Problem::new(format!("The list has more than {limit} time zones."))
                    .hint("Remove some lines."),
            );
        }
        let zone = zone::find(name).map_err(|problem| problem.at(place..place + name.len()))?;
        let time = moment.time.with_time_zone(zone);
        let offset = time.offset().seconds();
        let distance = |seconds: i32| Cell::ordered(zone::offset(seconds), f64::from(seconds));
        rows.push(vec![
            zone::name(time.time_zone()).into(),
            local(&time).into(),
            weekday_name(time.weekday()).into(),
            distance(offset),
            distance(offset - here),
        ]);
    }
    Ok(with_notes(moment)
        .facts(
            "",
            vec![
                Fact::new("Local time", local(&moment.time)).note(zone::name(&clock.zone)),
                Fact::new("From now", clock.distance(moment.time.timestamp())),
            ],
        )
        .with(Table {
            title: "Time zones".to_owned(),
            columns: vec![
                Column::new("Place"),
                Column::code("Time"),
                Column::new("Weekday"),
                Column::number("From UTC"),
                Column::number("From this Mac"),
            ],
            rows,
        }))
}
