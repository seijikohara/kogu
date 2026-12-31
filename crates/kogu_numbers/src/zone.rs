//! Time zones by their names.

use jiff::{
    Span, ZonedDateTime,
    civil::DateTime,
    tz::{AmbiguousOffset, Offset, TimeZone},
};
use kogu_tool::{Field, Problem};

use crate::clock::{self, Clock};

/// The names that the window offers.
const SUGGESTIONS: &[&str] = &[
    "UTC",
    "America/Los_Angeles",
    "America/Denver",
    "America/Chicago",
    "America/New_York",
    "America/Sao_Paulo",
    "Europe/London",
    "Europe/Paris",
    "Europe/Berlin",
    "Europe/Moscow",
    "Africa/Cairo",
    "Africa/Johannesburg",
    "Asia/Dubai",
    "Asia/Kolkata",
    "Asia/Singapore",
    "Asia/Shanghai",
    "Asia/Seoul",
    "Asia/Tokyo",
    "Australia/Sydney",
    "Pacific/Auckland",
];

/// The abbreviations with one meaning. RFC 2822 defines the American ones.
const ABBREVIATIONS: &[(&str, i32)] = &[
    ("EST", -5),
    ("EDT", -4),
    ("CST", -6),
    ("CDT", -5),
    ("MST", -7),
    ("MDT", -6),
    ("PST", -8),
    ("PDT", -7),
    ("JST", 9),
    ("KST", 9),
    ("CEST", 2),
];

/// The parts of a name before the city. A list of all names would take seconds, because
/// the library opens each file of the database for it.
const REGIONS: &[&str] = &[
    "Africa",
    "America",
    "America/Argentina",
    "America/Indiana",
    "America/Kentucky",
    "America/North_Dakota",
    "Antarctica",
    "Asia",
    "Atlantic",
    "Australia",
    "Europe",
    "Indian",
    "Pacific",
];

/// The field for a time zone. An empty field selects the zone of the Mac.
pub(crate) fn field() -> Field {
    Field::line("zone", "Time zone")
        .hint("The time zone of this Mac")
        .help("Type a name such as Europe/Paris, a city, or an offset such as +09:00.")
        .suggest(SUGGESTIONS)
        .optional()
}

/// Returns the time zone of the field.
///
/// # Errors
///
/// Returns a problem if no time zone has the name.
pub(crate) fn read(text: &str, clock: &Clock) -> Result<TimeZone, Problem> {
    if text.trim().is_empty() {
        return Ok(clock.zone.clone());
    }
    find(text).map_err(|problem| problem.in_field("zone"))
}

/// Returns the time zone with a name, a city, an abbreviation, or an offset.
///
/// # Errors
///
/// Returns a problem if no time zone has the name.
pub(crate) fn find(text: &str) -> Result<TimeZone, Problem> {
    let text = text.trim();
    if let Some(zone) = short(text) {
        return Ok(zone);
    }
    let name = text.replace(' ', "_");
    if let Ok(zone) = TimeZone::get(&name) {
        return Ok(zone);
    }
    let mut cities = REGIONS.iter().map(|region| format!("{region}/{name}"));
    let zone = cities.find_map(|city| TimeZone::get(&city).ok());
    zone.ok_or_else(|| {
        Problem::new(format!("No time zone has the name {text}."))
            .hint("Type a name such as Asia/Tokyo, or an offset such as +09:00.")
    })
}

/// Returns the time zone of an abbreviation or of an offset, such as `JST` or `+0900`.
pub(crate) fn short(text: &str) -> Option<TimeZone> {
    if ["Z", "UTC", "GMT"]
        .iter()
        .any(|name| text.eq_ignore_ascii_case(name))
    {
        return Some(TimeZone::UTC);
    }
    let is_same = |(name, _): &&(&str, i32)| text.eq_ignore_ascii_case(name);
    if let Some((_, hours)) = ABBREVIATIONS.iter().find(is_same) {
        return Some(TimeZone::fixed(Offset::from_seconds(hours * 3600).ok()?));
    }
    let prefix = text
        .get(..3)
        .filter(|prefix| prefix.eq_ignore_ascii_case("UTC") || prefix.eq_ignore_ascii_case("GMT"));
    let offset = prefix.map_or(text, |prefix| &text[prefix.len()..]);
    let (sign, digits) = match offset.split_at_checked(1)? {
        ("+", digits) => (1, digits),
        ("-", digits) => (-1, digits),
        _ => return None,
    };
    let (hours, minutes) = match digits.split_once(':') {
        Some(parts) => parts,
        None if digits.len() == 4 => digits.split_at_checked(2)?,
        None => (digits, "00"),
    };
    let is_number = |text: &str| {
        matches!(text.len(), 1..=2) && text.bytes().all(|digit| digit.is_ascii_digit())
    };
    if !is_number(hours) || !is_number(minutes) || minutes.len() != 2 {
        return None;
    }
    let (hours, minutes): (i32, i32) = (hours.parse().ok()?, minutes.parse().ok()?);
    let offset = Offset::from_seconds(sign * (hours * 3600 + minutes * 60)).ok()?;
    (minutes < 60).then(|| TimeZone::fixed(offset))
}

/// Returns the name of a time zone, or its offset.
pub(crate) fn name(zone: &TimeZone) -> String {
    match (zone.iana_name(), zone.to_fixed_offset()) {
        (Some(name), _) => name.to_owned(),
        (None, Ok(offset)) => format!("UTC{offset}"),
        (None, Err(_)) => "this Mac".to_owned(),
    }
}

/// Returns an offset with hours and minutes, such as `+09:00`.
pub(crate) fn offset(seconds: i32) -> String {
    let sign = if seconds < 0 { '-' } else { '+' };
    let minutes = seconds.abs() / 60;
    format!("{sign}{:02}:{:02}", minutes / 60, minutes % 60)
}

/// Returns the time at which the clocks of a time zone show `time`, and a sentence if the
/// clocks skip or repeat the time.
///
/// # Errors
///
/// Returns a problem if the time is outside the years that the tool supports.
pub(crate) fn place(
    time: DateTime,
    zone: &TimeZone,
) -> Result<(ZonedDateTime, Option<String>), Problem> {
    let ambiguous = zone.to_ambiguous_zoned_datetime(time);
    let kind = ambiguous.offset();
    let placed = ambiguous.compatible().map_err(|_| out_of_range())?;
    let caution = match kind {
        AmbiguousOffset::Unambiguous { .. } => None,
        AmbiguousOffset::Gap { .. } => Some(format!(
            "{} The result uses {}.",
            skipped(time, zone),
            placed.time()
        )),
        AmbiguousOffset::Fold { before, after } => Some(format!(
            "{} The result uses the first one, with the offset {}. Add {} to the time for the \
             second one.",
            repeated(time, zone),
            offset(before.seconds()),
            offset(after.seconds())
        )),
    };
    Ok((placed, caution))
}

/// Adds a duration to a time, and returns sentences about changes of the clocks. The
/// duration can end at a time that the clocks skip or repeat.
///
/// # Errors
///
/// Returns a problem if the result is outside the years that the tool supports.
pub(crate) fn add(
    start: &ZonedDateTime,
    span: Span,
) -> Result<(ZonedDateTime, Vec<String>), Problem> {
    let failed = |_| out_of_range();
    let end = start.checked_add(span).map_err(failed)?;
    let zone = end.time_zone();
    let mut cautions = Vec::new();
    // The library first adds the days on the calendar, and then the hours on the clock.
    let days = Span::new()
        .try_years(span.get_years())
        .and_then(|days| days.try_months(span.get_months()))
        .and_then(|days| days.try_weeks(span.get_weeks()))
        .and_then(|days| days.try_days(span.get_days()))
        .map_err(failed)?;
    let on_calendar = start.datetime().checked_add(days).map_err(failed)?;
    let placed = zone.to_ambiguous_zoned_datetime(on_calendar);
    if !days.is_zero() && matches!(placed.offset(), AmbiguousOffset::Gap { .. }) {
        cautions.push(format!(
            "{} The calculation uses {}.",
            skipped(on_calendar, zone),
            placed.compatible().map_err(failed)?.time()
        ));
    }
    let ambiguous = zone.to_ambiguous_zoned_datetime(end.datetime());
    if let AmbiguousOffset::Fold { before, .. } = ambiguous.offset() {
        let name = if end.offset() == before {
            "first"
        } else {
            "second"
        };
        cautions.push(format!(
            "{} The result is the {name} one, with the offset {}.",
            repeated(end.datetime(), zone),
            offset(end.offset().seconds())
        ));
    }
    Ok((end, cautions))
}

/// Returns a sentence about a time that the clocks skip.
fn skipped(time: DateTime, zone: &TimeZone) -> String {
    format!(
        "{} does not exist on {} in {}, because the clocks move forward.",
        time.time(),
        clock::date(time.date()),
        name(zone)
    )
}

/// Returns a sentence about a time that the clocks repeat.
fn repeated(time: DateTime, zone: &TimeZone) -> String {
    format!(
        "{} occurs twice on {} in {}, because the clocks move back.",
        time.time(),
        clock::date(time.date()),
        name(zone)
    )
}

/// Returns the problem for a time outside the supported years.
pub(crate) fn out_of_range() -> Problem {
    Problem::new("The time is outside the years from -9999 to 9999.")
        .hint("Use a time inside the years.")
}
