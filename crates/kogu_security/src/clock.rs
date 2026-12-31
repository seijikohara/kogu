//! The present time, and texts for other times.

use std::time::SystemTime;

use jiff::{SignedDuration, Timestamp, civil, tz::TimeZone};
use kogu_tool::format;

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
/// The average length of a year in the Gregorian calendar, in seconds.
const YEAR: i64 = 31_556_952;

/// The last second of the year 9999, in seconds after 1970. A certificate without an end
/// has the time as its end (RFC 5280, 4.1.2.5).
pub const LAST_SECOND: i64 = 253_402_300_799;

/// The present time and the time zone of the user. A test uses a fixed time.
#[derive(Clone, Debug)]
pub struct Clock {
    now: Timestamp,
    zone: TimeZone,
}

impl Clock {
    /// Returns the clock of the Mac.
    pub fn system() -> Self {
        Self {
            now: Timestamp::now(),
            zone: TimeZone::system(),
        }
    }

    /// Returns a clock that shows `now` in the time zone of the Mac.
    pub fn at(now: SystemTime) -> Self {
        Self {
            now: Timestamp::try_from(now).unwrap_or_else(|_| Timestamp::now()),
            zone: TimeZone::system(),
        }
    }

    /// Returns a clock that shows a number of seconds after 1970 in UTC.
    #[cfg(test)]
    pub fn fixed(second: i64) -> Self {
        Self {
            now: Timestamp::from_second(second).unwrap(),
            zone: TimeZone::UTC,
        }
    }

    /// Returns the present time in seconds after 1970.
    pub fn second(&self) -> i64 {
        self.now.as_second()
    }

    /// Returns a time, such as `2026-12-31 10:15:00 +09:00`. `None` means that the number
    /// is outside the years that a date can have.
    pub fn date_time(&self, second: i64) -> Option<String> {
        let Ok(time) = Timestamp::from_second(second) else {
            return utc(second);
        };
        let time = time.to_zoned_datetime(self.zone.clone());
        Some(time.strftime("%Y-%m-%d %H:%M:%S %:z").to_string())
    }

    /// Returns the distance from the present time, such as `3 days ago` or `in 5 minutes`.
    pub fn distance(&self, second: i64) -> String {
        let distance = second.saturating_sub(self.second());
        let length = duration(distance);
        match distance {
            0 => "now".to_owned(),
            ..0 => format!("{length} ago"),
            _ => format!("in {length}"),
        }
    }
}

/// Returns a time in UTC. The function knows all days until the end of the year 9999. A
/// time with a zone ends one day earlier, because the zone can move it into the next year.
fn utc(second: i64) -> Option<String> {
    let start = civil::date(1970, 1, 1).at(0, 0, 0, 0);
    let time = start.checked_add(SignedDuration::from_secs(second)).ok()?;
    Some(time.strftime("%Y-%m-%d %H:%M:%S +00:00").to_string())
}

/// Returns a number of seconds in the largest unit with at least two complete parts, such
/// as `47 hours`. The sign has no effect.
pub fn duration(seconds: i64) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_distance_has_one_unit() {
        let clock = Clock::fixed(1_000_000_000);
        let distance = |seconds| clock.distance(1_000_000_000 + seconds);
        assert_eq!(distance(0), "now");
        assert_eq!(distance(1), "in 1 second");
        assert_eq!(distance(-119), "119 seconds ago");
        assert_eq!(distance(120), "in 2 minutes");
        assert_eq!(distance(-7200), "2 hours ago");
        assert_eq!(distance(-47 * HOUR), "47 hours ago");
        assert_eq!(distance(3 * DAY), "in 3 days");
        assert_eq!(distance(397 * DAY), "in 397 days");
        assert_eq!(distance(-10 * YEAR), "10 years ago");
        clock.distance(i64::MIN);
        clock.distance(i64::MAX);
    }

    #[test]
    fn a_time_has_the_offset_of_its_zone() {
        // `date -u -r 1798679700` prints `Thu Dec 31 01:15:00 UTC 2026`.
        let mut clock = Clock::fixed(0);
        let utc = clock.date_time(1_798_679_700).unwrap();
        assert_eq!(utc, "2026-12-31 01:15:00 +00:00");
        clock.zone = TimeZone::fixed(jiff::tz::offset(9));
        let tokyo = clock.date_time(1_798_679_700).unwrap();
        assert_eq!(tokyo, "2026-12-31 10:15:00 +09:00");
        // `date -u -r 253402300799` prints `Fri Dec 31 23:59:59 UTC 9999`.
        let last = clock.date_time(LAST_SECOND).unwrap();
        assert_eq!(last, "9999-12-31 23:59:59 +00:00");
        assert_eq!(clock.date_time(LAST_SECOND + 1), None);
        assert_eq!(clock.date_time(i64::MAX), None);
    }
}
