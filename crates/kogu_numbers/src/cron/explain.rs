//! Explains expressions in English.

use kogu_tool::format;

use super::{
    dialect::Dialect,
    schedule::{Entry, Plan, Schedule, Special, weekday},
    unit::Unit,
};

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const WEEKDAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
/// The most times of a day that a sentence lists.
const LISTED_TIMES: usize = 6;

/// Returns a sentence with the meaning of an expression.
pub(super) fn plan(plan: &Plan) -> String {
    match plan {
        Plan::Startup => "Once after each start of the computer.".to_owned(),
        Plan::Interval(seconds) => format!("Every {}.", interval(*seconds)),
        Plan::Schedule(schedule) => format!("{}.", explain(schedule)),
    }
}

/// Returns an interval with its units. One unit has no number.
fn interval(seconds: i64) -> String {
    let units = [
        (86_400, "day", i64::MAX),
        (3600, "hour", 24),
        (60, "minute", 60),
        (1, "second", 60),
    ];
    let parts = units.iter().filter_map(|(size, noun, most)| {
        let amount = seconds / size % most;
        (amount > 0).then_some((amount, *noun))
    });
    let parts: Vec<_> = parts.collect();
    if let [(1, noun)] = parts.as_slice() {
        return (*noun).to_owned();
    }
    let parts = parts.iter().map(|(amount, noun)| count(*amount, noun));
    parts.collect::<Vec<_>>().join(" ")
}

fn count(amount: i64, noun: &str) -> String {
    format::count(usize::try_from(amount).unwrap_or_default(), noun)
}

/// Returns whether the job runs once at each time of its days, and not in intervals. Cron
/// on Linux treats both kinds differently after a change of the clocks.
pub(super) fn has_fixed_times(schedule: &Schedule) -> bool {
    let units = [Unit::Second, Unit::Minute, Unit::Hour];
    let mut entries = units.iter().filter_map(|unit| schedule.entry(*unit));
    entries.all(|entry| !entry.text.starts_with('*'))
}

fn explain(schedule: &Schedule) -> String {
    let (mut text, is_time) = times(schedule);
    let days = days(schedule);
    if days.is_empty() && is_time {
        text.push_str(" every day");
    }
    text.push_str(&days);
    if let Some(months) = schedule.entry(Unit::Month).filter(|entry| !entry.is_any()) {
        text.push_str(&span("in", months, schedule.dialect));
    }
    if let Some(years) = schedule.entry(Unit::Year).filter(|entry| !entry.is_any()) {
        text.push_str(&span("in", years, schedule.dialect));
    }
    text
}

/// Returns the times of the day, and whether the text lists all of them.
fn times(schedule: &Schedule) -> (String, bool) {
    let seconds = schedule.values(Unit::Second);
    let minutes = schedule.values(Unit::Minute);
    let hours = schedule.values(Unit::Hour);
    let is_short = minutes.len() * hours.len() * seconds.len() <= LISTED_TIMES;
    if is_short && has_fixed_times(schedule) {
        let mut times = Vec::new();
        for hour in hours {
            for minute in minutes {
                for second in seconds {
                    let second = match second {
                        0 => String::new(),
                        second => format!(":{second:02}"),
                    };
                    times.push(format!("{hour:02}:{minute:02}{second}"));
                }
            }
        }
        return (format!("At {}", list(&times)), true);
    }
    let minute = schedule.entry(Unit::Minute);
    let hour = schedule.entry(Unit::Hour);
    let (Some(minute), Some(hour)) = (minute, hour) else {
        return (String::new(), false);
    };
    let (minute_text, is_often) = clock_part(minute);
    let minute_text = format!("{minute_text}{}", hour_part(hour, is_often));
    let second = schedule.entry(Unit::Second);
    let Some(second) = second.filter(|entry| entry.values != [0]) else {
        return (minute_text, false);
    };
    let (second_text, _) = clock_part(second);
    if minute.is_any() && hour.is_any() && second.parts.iter().all(|part| part.is_all) {
        return (second_text, false);
    }
    let mut characters = minute_text.chars();
    let first = characters.next().map(|c| c.to_ascii_lowercase());
    let rest = characters.as_str();
    let first = first.map(String::from).unwrap_or_default();
    (format!("{second_text}, {first}{rest}"), false)
}

/// Explains the second or the minute. The second value tells whether the job runs in
/// regular intervals.
fn clock_part(entry: &Entry) -> (String, bool) {
    let noun = entry.unit.noun();
    match entry.single() {
        Some(part) if part.first < part.last => {
            let text = match part.step {
                1 => format!("Every {noun}"),
                step => format!("Every {step} {noun}s"),
            };
            let is_complete = part.first == 0 && part.last == 59;
            if is_complete {
                (text, true)
            } else {
                (
                    format!("{text} from {noun} {} to {noun} {}", part.first, part.last),
                    false,
                )
            }
        }
        _ => {
            let values = numbers(&entry.values);
            let ending = if entry.values.len() == 1 { "" } else { "s" };
            let article = if entry.values.len() == 1 { "" } else { "the " };
            (format!("At {article}{noun}{ending} {values}"), false)
        }
    }
}

fn hour_part(entry: &Entry, is_often: bool) -> String {
    if entry.is_any() {
        return if is_often {
            String::new()
        } else {
            " of every hour".to_owned()
        };
    }
    let preposition = if is_often { "in" } else { "of" };
    match entry.single() {
        Some(part) if part.first < part.last => {
            let limits = format!("from {:02}:00 to {:02}:59", part.first, part.last);
            match part.step {
                1 if is_often => format!(" {limits}"),
                1 => format!(" of every hour {limits}"),
                step if part.first == 0 && part.last == 23 => {
                    format!(" {preposition} every {} hour", ordinal(step))
                }
                step => format!(" {preposition} every {} hour {limits}", ordinal(step)),
            }
        }
        _ => {
            let ending = if entry.values.len() == 1 { "" } else { "s" };
            format!(" {preposition} the hour{ending} {}", numbers(&entry.values))
        }
    }
}

/// Returns the days of an expression, or an empty text for each day.
fn days(schedule: &Schedule) -> String {
    let phrase = |unit| {
        let entry = schedule.entry(unit).filter(|entry| !entry.is_any())?;
        Some(day_part(entry, schedule.dialect))
    };
    match (phrase(Unit::Day), phrase(Unit::Weekday)) {
        (Some(day), Some(weekday)) if needs_both_days(schedule) => {
            format!("{day}, and only{weekday}")
        }
        (Some(day), Some(weekday)) => format!("{day} or{weekday}"),
        (day, weekday) => day.or(weekday).unwrap_or_default(),
    }
}

/// Returns whether a day must match the day of the month and the weekday. The manual of
/// cron on Linux requires both if one of the fields starts with an asterisk.
pub(super) fn needs_both_days(schedule: &Schedule) -> bool {
    let mut fields = [Unit::Day, Unit::Weekday]
        .iter()
        .filter_map(|unit| schedule.entry(*unit));
    fields.any(|entry| entry.text.starts_with(['*', '?']))
}

fn day_part(entry: &Entry, dialect: Dialect) -> String {
    let mut parts = Vec::new();
    if !entry.values.is_empty() {
        parts.push(span("on", entry, dialect));
    }
    for special in &entry.specials {
        let day = |day: u16| WEEKDAYS[usize::from(day % 7)];
        parts.push(match special {
            Special::BeforeLast(0) => " on the last day of the month".to_owned(),
            Special::BeforeLast(distance) => format!(
                " on the {} day before the last day of the month",
                ordinal(*distance)
            ),
            Special::LastWorkday => {
                " on the last day from Monday to Friday of the month".to_owned()
            }
            Special::Nearest(number) => {
                format!(" on the day from Monday to Friday nearest to day {number} of the month")
            }
            Special::LastOf(weekday) => format!(" on the last {} of the month", day(*weekday)),
            Special::Nth(weekday, index) => {
                format!(" on the {} {} of the month", ordinal(*index), day(*weekday))
            }
        });
    }
    parts.join(" and")
}

/// Explains the values of a day, a month, or a year. The text starts with a space.
fn span(preposition: &str, entry: &Entry, dialect: Dialect) -> String {
    let name = |value: u16| match entry.unit {
        Unit::Weekday => WEEKDAYS[usize::from(value % 7)].to_owned(),
        Unit::Month => MONTHS[usize::from((value + 11) % 12)].to_owned(),
        _ => value.to_string(),
    };
    let is_day = entry.unit == Unit::Day;
    let part = entry.single().filter(|part| part.first != part.last);
    match part {
        Some(part) if part.step == 1 => {
            let ends = [part.first, part.last].map(|value| {
                let value = weekday(value, entry.unit, dialect);
                name(value)
            });
            let [first, last] = ends;
            if is_day {
                format!(" {preposition} the days {first} to {last} of the month")
            } else {
                format!(" from {first} to {last}")
            }
        }
        _ => {
            let names: Vec<_> = entry.values.iter().map(|value| name(*value)).collect();
            let names = list(&names);
            match (is_day, entry.values.len()) {
                (true, 1) => format!(" {preposition} day {names} of the month"),
                (true, _) => format!(" {preposition} the days {names} of the month"),
                _ => format!(" {preposition} {names}"),
            }
        }
    }
}

/// Explains one field for the list of the fields.
pub(super) fn field(entry: &Entry, dialect: Dialect) -> String {
    if entry.is_any() {
        return format!("Each {}", entry.unit.noun());
    }
    match entry.unit {
        Unit::Second | Unit::Minute => clock_part(entry).0,
        Unit::Hour => numbers(&entry.values),
        Unit::Day | Unit::Weekday => capital(day_part(entry, dialect).trim()),
        Unit::Month | Unit::Year => capital(span("in", entry, dialect).trim()),
    }
}

fn capital(text: &str) -> String {
    let mut characters = text.chars();
    let first = characters.next().map(|c| c.to_ascii_uppercase());
    first.into_iter().chain(characters).collect()
}

fn numbers(values: &[u16]) -> String {
    let values: Vec<_> = values.iter().map(u16::to_string).collect();
    list(&values)
}

/// Joins texts with commas and with `and`.
fn list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [item] => item.clone(),
        [first, second] => format!("{first} and {second}"),
        [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
    }
}

/// Returns a number with its ending, such as `2nd`.
fn ordinal(number: u16) -> String {
    let ending = match (number % 10, number % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{number}{ending}")
}
