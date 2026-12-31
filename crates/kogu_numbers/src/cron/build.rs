//! Builds expressions from fields.

use kogu_tool::{Choice, Field, Input};

use super::dialect::Dialect;

const MINUTES: &str = "minutes";
const HOUR: &str = "hour";
const DAY: &str = "day";
const WEEK: &str = "week";
const MONTH: &str = "month";
pub(super) const EVERY: &[Choice] = &[
    Choice::new(MINUTES, "Minutes"),
    Choice::new(HOUR, "Hour"),
    Choice::new(DAY, "Day"),
    Choice::new(WEEK, "Week"),
    Choice::new(MONTH, "Month"),
];
pub(super) const WEEKDAYS: &[Choice] = &[
    Choice::new("monday", "Monday"),
    Choice::new("tuesday", "Tuesday"),
    Choice::new("wednesday", "Wednesday"),
    Choice::new("thursday", "Thursday"),
    Choice::new("friday", "Friday"),
    Choice::new("saturday", "Saturday"),
    Choice::new("sunday", "Sunday"),
    Choice::new("workdays", "Monday to Friday"),
    Choice::new("weekend", "Saturday and Sunday"),
];
const DEFAULT_INTERVAL: i64 = 5;
const DEFAULT_HOUR: i64 = 9;

/// Returns the fields for the selected frequency.
pub(super) fn fields(input: &Input) -> Vec<Field> {
    let every = Field::choice("every", "Every", EVERY).preselect(DAY);
    let minute = Field::number("minute", "Minute", 0, 0, 59);
    let hour = Field::number("hour", "Hour", DEFAULT_HOUR, 0, 23);
    match input.choice("every") {
        MINUTES => vec![
            every,
            Field::number("interval", "Minutes between runs", DEFAULT_INTERVAL, 1, 59),
        ],
        HOUR => vec![every, minute],
        WEEK => vec![
            every,
            Field::choice("weekday", "Weekday", WEEKDAYS),
            hour,
            minute,
        ],
        MONTH => vec![every, Field::number("day", "Day", 1, 1, 31), hour, minute],
        _ => vec![every, hour, minute],
    }
}

/// Returns the weekday of a crontab, and the weekday of Quartz and AWS. The names have the
/// same meaning in all forms, and the numbers of Quartz differ from the numbers of cron.
fn weekday(id: &str) -> (&'static str, &'static str) {
    match id {
        "tuesday" => ("2", "TUE"),
        "wednesday" => ("3", "WED"),
        "thursday" => ("4", "THU"),
        "friday" => ("5", "FRI"),
        "saturday" => ("6", "SAT"),
        "sunday" => ("0", "SUN"),
        "workdays" => ("1-5", "MON-FRI"),
        "weekend" => ("0,6", "SAT,SUN"),
        _ => ("1", "MON"),
    }
}

/// Returns the expression for the values of the fields.
pub(super) fn expression(input: &Input, dialect: Dialect) -> String {
    let number = |id| input.number(id).to_string();
    let every = input.choice("every");
    let minute = match (every, input.number("interval")) {
        (MINUTES, 1) => "*".to_owned(),
        (MINUTES, interval) => format!("*/{interval}"),
        _ => number("minute"),
    };
    let hour = match every {
        MINUTES | HOUR => "*".to_owned(),
        _ => number("hour"),
    };
    let has_specials = dialect.has_specials();
    let any = if has_specials { "?" } else { "*" };
    let (day, weekday) = match every {
        WEEK => {
            let (number, name) = weekday(input.choice("weekday"));
            (any.to_owned(), if has_specials { name } else { number })
        }
        MONTH => (number("day"), any),
        _ => ("*".to_owned(), any),
    };
    let common = format!("{minute} {hour} {day} * {weekday}");
    match dialect {
        Dialect::Unix => common,
        Dialect::Seconds | Dialect::Quartz => format!("0 {common}"),
        Dialect::Aws => format!("cron({common} *)"),
    }
}
