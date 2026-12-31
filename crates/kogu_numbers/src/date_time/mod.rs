//! The tool that converts, compares, and calculates dates and times.

mod civil;
mod era;
mod moment;
mod results;
#[cfg(test)]
mod tests;

use jiff::Timestamp;
use kogu_tool::{
    Choice, Clip, Confidence, Control, Field, Group, Info, Input, Language, Problem, Recognition,
    Report, Tool,
};

pub(crate) use civil::weekday_name;

use crate::{
    clock::{self, Clock},
    zone,
};

static INFO: Info = Info {
    id: "date-time",
    name: "Date and Time",
    summary: "Convert, compare, and calculate dates and times",
    group: Group::Numbers,
    keywords: &[
        "unix",
        "timestamp",
        "epoch",
        "iso 8601",
        "rfc 3339",
        "timezone",
        "utc",
        "duration",
        "era",
    ],
    icon: "clock",
    contacts: None,
};

const CONVERT: &str = "convert";
const DIFFERENCE: &str = "difference";
const ADD: &str = "add";
const ZONES: &str = "zones";
const MODES: &[Choice] = &[
    Choice::new(CONVERT, "Convert"),
    Choice::new(DIFFERENCE, "Difference"),
    Choice::new(ADD, "Add"),
    Choice::new(ZONES, "Time zones"),
];

const TIMES: &[&str] = &["now", "today", "tomorrow 9am", "in 3 hours", "2 days ago"];
const DURATIONS: &[&str] = &["1 hour", "2 weeks 3 days", "-90 minutes", "P1M"];
const TIME_HINT: &str = "A date, a Unix time, or now";

/// The longest text that the start page reads as a time.
const RECOGNIZED_LENGTH: usize = 64;
/// The Unix times from 1990 to 2100, in seconds.
const RECOGNIZED_SECONDS: std::ops::Range<i64> = 631_152_000..4_102_444_800;

/// Converts, compares, and calculates dates and times.
#[derive(Debug)]
pub(crate) struct DateTime {
    /// Returns the present time and the time zone of the user.
    pub(crate) clock: fn() -> Clock,
}

impl Tool for DateTime {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn modes(&self) -> &'static [Choice] {
        MODES
    }

    fn fields(&self, input: &Input) -> Vec<Field> {
        let source = |label| Field::line("source", label).hint(TIME_HINT).suggest(TIMES);
        match input.mode() {
            DIFFERENCE => vec![
                source("Start"),
                Field::line("end", "End").hint(TIME_HINT).suggest(TIMES),
            ],
            ADD => vec![
                source("Time"),
                Field::line("amount", "Duration")
                    .hint("Such as 2 weeks 3 days, or P1M")
                    .help("A minus sign subtracts the duration.")
                    .suggest(DURATIONS),
                zone::field(),
            ],
            ZONES => vec![
                source("Time"),
                Field::text("zones", "Time zones", Language::Plain)
                    .hint("One name or one city per line")
                    .help("An empty field shows 8 large cities.")
                    .optional(),
            ],
            _ => vec![source("Time"), zone::field()],
        }
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        let clock = (self.clock)();
        let read = |id: &'static str, zone| {
            moment::read(input.text(id), zone, &clock).map_err(|problem| problem.in_field(id))
        };
        match input.mode() {
            DIFFERENCE => {
                let start = read("source", &clock.zone)?;
                let end = read("end", &clock.zone)?;
                results::difference(&start, &end)
            }
            ADD => {
                let zone = zone::read(input.text("zone"), &clock)?;
                let start = read("source", &zone)?;
                let sum = results::add(start, input.text("amount"))
                    .map_err(|problem| problem.in_field("amount"))?;
                Ok(results::describe(&sum, &clock))
            }
            ZONES => {
                let time = read("source", &clock.zone)?;
                results::zones(&time, input.text("zones"), &clock, control)
                    .map_err(|problem| problem.in_field("zones"))
            }
            _ => {
                let zone = zone::read(input.text("zone"), &clock)?;
                Ok(results::describe(&read("source", &zone)?, &clock))
            }
        }
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Text(text) = clip else {
            return None;
        };
        if text.len() > RECOGNIZED_LENGTH {
            return None;
        }
        let input = Input::new(CONVERT).with("source", text);
        if text.bytes().all(|c| c.is_ascii_digit()) {
            let (unit, divisor) = match text.len() {
                10 => ("seconds", 1),
                13 => ("milliseconds", 1000),
                _ => return None,
            };
            let second = text.parse::<i64>().ok()? / divisor;
            if !RECOGNIZED_SECONDS.contains(&second) {
                return None;
            }
            let time = Timestamp::from_second(second).ok()?;
            let date = clock::date(time.to_zoned_datetime((self.clock)().zone).date());
            let description = format!("Unix time in {unit}, {date}");
            return Some(Recognition::new(Confidence::Possible, description, input));
        }
        let head = text.as_bytes().get(..16)?;
        let has_form = head
            .iter()
            .zip(b"0000-00-00T00:00")
            .all(|(c, form)| match form {
                b'0' => c.is_ascii_digit(),
                b'T' => matches!(c, b'T' | b't' | b' '),
                _ => c == form,
            });
        if !has_form {
            return None;
        }
        let date = text.parse::<jiff::civil::DateTime>().ok()?.date();
        let description = format!("Date and time, {}", clock::date(date));
        Some(Recognition::new(Confidence::Likely, description, input))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        let input = Input::new(mode);
        Some(match mode {
            DIFFERENCE => input
                .with("source", "2026-04-01 09:00")
                .with("end", "2026-12-31 18:30"),
            ADD => input
                .with("source", "2026-12-31 10:00")
                .with("amount", "2 weeks 3 days"),
            ZONES => input.with("source", "2026-12-31 10:00"),
            _ => input.with("source", "1798678800"),
        })
    }
}
