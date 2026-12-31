//! Calculates the next runs of an expression.

use jiff::{
    Timestamp, ZonedDateTime,
    civil::{Date, Time},
    tz::{AmbiguousOffset, TimeZone},
};
use kogu_tool::{Control, Problem};

use super::{
    explain,
    schedule::{Plan, Schedule, Special},
    unit::Unit,
};
use crate::{clock, zone};

/// The days of a search without a run. 29 February has the same weekday after 28 years,
/// and after 40 years around the year 2100.
const HORIZON: usize = 366 * 41;

/// The next runs.
#[derive(Debug, Default)]
pub(super) struct Runs {
    pub(super) times: Vec<ZonedDateTime>,
    /// Sentences about the changes of the clocks between the runs.
    pub(super) cautions: Vec<String>,
}

/// Returns the next runs after `now`.
///
/// # Errors
///
/// Returns a problem if the user canceled the tool.
pub(super) fn next(
    plan: &Plan,
    now: Timestamp,
    zone: &TimeZone,
    amount: usize,
    control: &Control,
) -> Result<Runs, Problem> {
    match plan {
        Plan::Startup => Ok(Runs::default()),
        Plan::Interval(seconds) => {
            let runs = (1..=amount).filter_map(|index| {
                let distance = seconds.checked_mul(i64::try_from(index).ok()?)?;
                let second = now.as_second().checked_add(distance)?;
                let time = Timestamp::from_second(second).ok()?;
                Some(time.to_zoned_datetime(zone.clone()))
            });
            Ok(Runs {
                times: runs.collect(),
                cautions: Vec::new(),
            })
        }
        Plan::Schedule(schedule) => search(schedule, now, zone, amount, control),
    }
}

fn search(
    schedule: &Schedule,
    now: Timestamp,
    zone: &TimeZone,
    amount: usize,
    control: &Control,
) -> Result<Runs, Problem> {
    let mut runs = Runs::default();
    let last_year = schedule.entry(Unit::Year);
    let last_year = last_year.and_then(|entry| entry.values.last().copied());
    let present = now.to_zoned_datetime(zone.clone());
    let mut date = present.date();
    // Only a year of an expression can be far in the future.
    let mut rest = HORIZON;
    while rest > 0 {
        let year = u16::try_from(date.year()).unwrap_or_default();
        if last_year.is_some_and(|last| year > last) {
            break;
        }
        let years = schedule.entry(Unit::Year);
        let has_year = years.is_none_or(|years| years.contains(year));
        if has_year {
            rest -= 1;
        }
        if has_year && matches(schedule, date) {
            control.check()?;
            // The clocks can show an hour again, so the hour before the present one counts.
            let first_hour = if date == present.date() {
                present.hour() - 1
            } else {
                0
            };
            for hour in schedule.values(Unit::Hour) {
                let Ok(hour) = i8::try_from(*hour) else {
                    continue;
                };
                if hour < first_hour {
                    continue;
                }
                runs_of_hour(schedule, date, hour, now, zone, &mut runs);
                if runs.times.len() >= amount {
                    runs.times.truncate(amount);
                    return Ok(runs);
                }
            }
        }
        let Ok(next) = date.tomorrow() else {
            break;
        };
        date = next;
    }
    Ok(runs)
}

/// Adds the runs of an hour that are after `now`.
fn runs_of_hour(
    schedule: &Schedule,
    date: Date,
    hour: i8,
    now: Timestamp,
    zone: &TimeZone,
    runs: &mut Runs,
) {
    let is_fixed = explain::has_fixed_times(schedule);
    let mut times = Vec::new();
    for minute in schedule.values(Unit::Minute) {
        for second in schedule.values(Unit::Second) {
            let (Ok(minute), Ok(second)) = (i8::try_from(*minute), i8::try_from(*second)) else {
                continue;
            };
            let Ok(time) = Time::new(hour, minute, second, 0) else {
                continue;
            };
            let time = date.to_datetime(time);
            let ambiguous = zone.to_ambiguous_timestamp(time);
            let kind = ambiguous.offset();
            let Ok(first) = ambiguous.compatible() else {
                continue;
            };
            let place = || {
                format!(
                    "{} on {} in {}",
                    time.time(),
                    clock::date(date),
                    zone::name(zone)
                )
            };
            match kind {
                AmbiguousOffset::Unambiguous { .. } => times.push(first),
                AmbiguousOffset::Gap { .. } if is_fixed && first > now => {
                    runs.cautions.push(format!(
                        "The clocks skip {}. Cron on Linux runs the job directly after the \
                         change, and many other schedulers skip the run.",
                        place()
                    ));
                }
                AmbiguousOffset::Gap { .. } => {}
                AmbiguousOffset::Fold { .. } => {
                    times.push(first);
                    if !is_fixed {
                        times.extend(ambiguous.later());
                    } else if first > now {
                        runs.cautions.push(format!(
                            "The time {} occurs twice. The table contains the first one, and \
                             some schedulers run the job twice.",
                            place()
                        ));
                    }
                }
            }
        }
    }
    times.sort_unstable();
    let times = times.into_iter().filter(|time| *time > now);
    runs.times
        .extend(times.map(|time| time.to_zoned_datetime(zone.clone())));
}

/// Returns whether the job runs on a day.
fn matches(schedule: &Schedule, date: Date) -> bool {
    let month = u16::try_from(date.month()).unwrap_or_default();
    if schedule
        .entry(Unit::Month)
        .is_some_and(|months| !months.contains(month))
    {
        return false;
    }
    let of_month = matches_day(schedule, Unit::Day, date);
    let of_week = matches_day(schedule, Unit::Weekday, date);
    if explain::needs_both_days(schedule) {
        of_month && of_week
    } else {
        of_month || of_week
    }
}

fn matches_day(schedule: &Schedule, unit: Unit, date: Date) -> bool {
    let Some(entry) = schedule.entry(unit) else {
        return true;
    };
    let number = |value: i8| u16::try_from(value).unwrap_or_default();
    let day = number(date.day());
    let last = number(date.days_in_month());
    let weekday = number(date.weekday().to_sunday_zero_offset());
    let value = if unit == Unit::Day { day } else { weekday };
    entry.contains(value)
        || entry.specials.iter().any(|special| match special {
            Special::BeforeLast(distance) => day + distance == last,
            Special::LastWorkday => day == workday(last, last, date),
            Special::Nearest(target) => *target <= last && day == workday(*target, last, date),
            Special::LastOf(target) => weekday == *target && day + 7 > last,
            Special::Nth(target, index) => weekday == *target && (day - 1) / 7 + 1 == *index,
        })
}

/// Returns the day from Monday to Friday nearest to `day` in the month of `date`.
fn workday(day: u16, last: u16, date: Date) -> u16 {
    let distance = i32::from(day) - i32::from(date.day());
    let weekday = i32::from(date.weekday().to_monday_zero_offset());
    match (weekday + distance).rem_euclid(7) {
        // Saturday
        5 if day == 1 => 3,
        5 => day - 1,
        // Sunday
        6 if day == last => day - 2,
        6 => day + 1,
        _ => day,
    }
}
