//! The present time, and texts for other times.

use jiff::{Timestamp, tz::TimeZone};
use kogu_tool::format;

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
/// The average length of a year in the Gregorian calendar, in seconds.
const YEAR: i64 = 31_556_952;

/// The present time and the time zone of the user. A test uses a fixed time.
#[derive(Clone, Debug)]
pub(crate) struct Clock {
    pub(crate) now: Timestamp,
    pub(crate) zone: TimeZone,
}

impl Clock {
    /// Returns the clock of the Mac.
    pub(crate) fn system() -> Self {
        Self {
            now: Timestamp::now(),
            zone: TimeZone::system(),
        }
    }

    /// Returns a clock in Tokyo that shows 10:00 on 31 December 2026.
    #[cfg(test)]
    pub(crate) fn fixed() -> Self {
        Self {
            // `TZ=Asia/Tokyo date -r 1798678800`
            now: Timestamp::from_second(1_798_678_800).unwrap(),
            zone: TimeZone::get("Asia/Tokyo").unwrap(),
        }
    }

    /// Returns the distance from the present time, such as `3 days ago` or `in 5 minutes`.
    pub(crate) fn distance(&self, time: Timestamp) -> String {
        let distance = time.as_second().saturating_sub(self.now.as_second());
        let length = duration(distance);
        match distance {
            0 => "now".to_owned(),
            ..0 => format!("{length} ago"),
            _ => format!("in {length}"),
        }
    }
}

/// Returns a number of seconds in the largest unit with at least two complete parts, such
/// as `47 hours`. The sign has no effect.
pub(crate) fn duration(seconds: i64) -> String {
    let seconds = seconds.saturating_abs();
    let (unit, noun) = match seconds {
        ..120 => (1, "second"),
        120..7200 => (MINUTE, "minute"),
        7200..172_800 => (HOUR, "hour"),
        _ if seconds < 2 * YEAR => (DAY, "day"),
        _ => (YEAR, "year"),
    };
    let amount = usize::try_from(seconds / unit).unwrap_or_default();
    format::count(amount, noun)
}

/// Returns a date inside a sentence, such as `31 December 2026`.
pub(crate) fn date(date: jiff::civil::Date) -> String {
    date.strftime("%-d %B %Y").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_distance_has_one_unit() {
        let clock = Clock::fixed();
        let distance =
            |seconds| clock.distance(Timestamp::from_second(1_798_678_800 + seconds).unwrap());
        assert_eq!(distance(0), "now");
        assert_eq!(distance(1), "in 1 second");
        assert_eq!(distance(-119), "119 seconds ago");
        assert_eq!(distance(120), "in 2 minutes");
        assert_eq!(distance(-47 * HOUR), "47 hours ago");
        assert_eq!(distance(3 * DAY), "in 3 days");
        assert_eq!(distance(-10 * YEAR), "10 years ago");
        assert!(clock.distance(Timestamp::MIN).ends_with("years ago"));
        assert_eq!(duration(i64::MIN), "292,277,024,626 years");
    }
}
