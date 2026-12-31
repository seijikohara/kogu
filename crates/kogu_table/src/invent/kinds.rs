//! The types of invented columns.

use jiff::{ToSpan as _, civil::Date};
use kogu_tool::Problem;

use super::{locale::Locale, pattern::Pattern, random::Random};
use crate::grid::{Cell, is_number};

/// The types that the window offers. A person can change the part after the name.
pub(super) const SUGGESTIONS: &[&str] = &[
    "id",
    "uuid",
    "name",
    "first name",
    "last name",
    "email",
    "phone",
    "company",
    "job",
    "street",
    "city",
    "postal code",
    "country",
    "integer 1..100",
    "decimal 0..1000",
    "boolean",
    "date 2026-01-01..2026-12-31",
    "time",
    "date and time",
    "choice red|green|blue",
    "words 3",
    "sentence",
    "ip address",
    "url",
    r"pattern [A-Z]{3}-\d{4}",
];

/// The names of the types. A longer name is before its start, such as `date`.
const NAMES: &[&str] = &[
    "date and time",
    "first name",
    "last name",
    "ip address",
    "postal code",
    "boolean",
    "choice",
    "city",
    "company",
    "country",
    "date",
    "decimal",
    "email",
    "id",
    "integer",
    "job",
    "name",
    "pattern",
    "phone",
    "sentence",
    "street",
    "time",
    "url",
    "uuid",
    "words",
];

/// The dates of a column without a range. A range that depends on the present day would
/// change the rows of a seed.
const DATES: &str = "2026-01-01..2026-12-31";
const INTEGERS: &str = "1..100";
const DECIMALS: &str = "0..1000";
const WORDS: usize = 3;
const MOST_WORDS: usize = 100;
/// The digits after the decimal point if the range has fewer digits.
const FEWEST_DECIMALS: usize = 2;
const MOST_DECIMALS: usize = 9;
/// The domains that RFC 2606 reserves for examples.
const DOMAINS: &[&str] = &["example.com", "example.org", "example.net"];
/// The addresses that RFC 5737 reserves for documentation.
const NETWORKS: &[&str] = &["192.0.2", "198.51.100", "203.0.113"];
const DAY_SECONDS: i64 = 86_400;
/// The streams of the values that several columns of a row share.
const PERSON_STREAM: usize = usize::MAX;
const PLACE_STREAM: usize = usize::MAX - 1;

/// The type of a column.
#[derive(Clone, Debug)]
pub(super) enum Kind {
    Id(i64),
    Uuid,
    Name,
    FirstName,
    LastName,
    Email,
    Phone,
    Company,
    Job,
    Street,
    City,
    PostalCode,
    Country,
    Integer(i64, i64),
    /// The range as whole numbers, and the number of digits after the decimal point.
    Decimal(i64, i64, usize),
    Boolean,
    Date(Date, i64),
    Time,
    DateTime(Date, i64),
    Choice(Vec<Cell>),
    Words(usize),
    Sentence,
    IpAddress,
    Url,
    Pattern(Pattern),
}

/// The position of a value and the source of its random numbers.
pub(super) struct Place<'a> {
    pub seed: &'a str,
    pub row: usize,
    pub column: usize,
    pub locale: &'static Locale,
}

impl Kind {
    /// Reads a type, such as `integer 1..100`.
    ///
    /// # Errors
    ///
    /// Returns a problem without the name of the column.
    pub fn parse(text: &str) -> Result<Self, Problem> {
        let text = text.trim();
        if text.is_empty() {
            return Err(Problem::new("The type is empty.")
                .hint("Select a type, such as name or integer 1..100."));
        }
        let (name, value) = split(text).ok_or_else(|| {
            Problem::new(format!("The type {text} does not exist."))
                .hint("Select a type from the list, such as name or integer 1..100.")
        })?;
        let or = |default| if value.is_empty() { default } else { value };
        let kind = match name {
            "id" if !value.is_empty() => {
                return value.parse().map(Self::Id).map_err(|_| {
                    Problem::new(format!("The first number {value} is not a whole number."))
                        .hint("Write a number after id, such as id 1000.")
                });
            }
            "integer" => {
                let (low, high) = range(or(INTEGERS), INTEGERS, |text| text.parse().ok())?;
                return Ok(Self::Integer(low, high));
            }
            "decimal" => return decimal(or(DECIMALS)),
            "date" => {
                let (first, days) = dates(or(DATES))?;
                return Ok(Self::Date(first, days));
            }
            "date and time" => {
                let (first, days) = dates(or(DATES))?;
                return Ok(Self::DateTime(first, days));
            }
            "choice" => return choice(value),
            "words" => return words(value),
            "pattern" => return Pattern::parse(value).map(Self::Pattern),
            "id" => Self::Id(1),
            "uuid" => Self::Uuid,
            "name" => Self::Name,
            "first name" => Self::FirstName,
            "last name" => Self::LastName,
            "email" => Self::Email,
            "phone" => Self::Phone,
            "company" => Self::Company,
            "job" => Self::Job,
            "street" => Self::Street,
            "city" => Self::City,
            "postal code" => Self::PostalCode,
            "country" => Self::Country,
            "boolean" => Self::Boolean,
            "time" => Self::Time,
            "sentence" => Self::Sentence,
            "ip address" => Self::IpAddress,
            _ => Self::Url,
        };
        if value.is_empty() {
            Ok(kind)
        } else {
            Err(Problem::new(format!(
                "The type {name} has no setting, but {value} is after it."
            ))
            .hint(format!("Write only {name}.")))
        }
    }

    /// Creates the value of a row.
    ///
    /// # Errors
    ///
    /// Returns a problem if a pattern creates a long text.
    pub fn create(&self, place: &Place<'_>) -> Result<Cell, Problem> {
        let locale = place.locale;
        let random = |stream| Random::new(place.seed, place.row, stream);
        let person = || locale.person(&mut random(PERSON_STREAM));
        let mut own = random(place.column);
        let own = &mut own;
        Ok(match self {
            Self::Id(first) => {
                let row = i64::try_from(place.row).unwrap_or(i64::MAX);
                Cell::number(first.saturating_add(row))
            }
            Self::Uuid => Cell::text(uuid(own.bits())),
            Self::Name => Cell::text(person().full_name()),
            Self::FirstName => Cell::text(person().first_name()),
            Self::LastName => Cell::text(person().last_name()),
            // The number makes the address of each row different.
            Self::Email => {
                let (login, number) = (person().login(), place.row + 1);
                Cell::text(format!("{login}{number}@{}", own.pick(DOMAINS)))
            }
            Self::Phone => Cell::text(locale.phone(own)),
            Self::Company => Cell::text(locale.company(own)),
            Self::Job => Cell::text(locale.job(own)),
            Self::Street => Cell::text(locale.street(own)),
            Self::City => Cell::text(locale.city(&mut random(PLACE_STREAM)).0),
            Self::PostalCode => {
                let form = locale.city(&mut random(PLACE_STREAM)).1;
                Cell::text(own.digits(form))
            }
            Self::Country => Cell::text(locale.country(own)),
            Self::Integer(low, high) => Cell::number(own.between(*low, *high)),
            Self::Decimal(low, high, digits) => {
                Cell::Number(scaled(own.between(*low, *high), *digits))
            }
            Self::Boolean => Cell::Boolean(own.below(2) == 1),
            Self::Date(first, days) => Cell::text(day(*first, own.between(0, *days)).to_string()),
            Self::Time => Cell::text(time(own.between(0, DAY_SECONDS - 1))),
            Self::DateTime(first, days) => {
                let date = day(*first, own.between(0, *days));
                let time = time(own.between(0, DAY_SECONDS - 1));
                Cell::text(format!("{date}T{time}Z"))
            }
            Self::Choice(values) => values[own.index(values.len())].clone(),
            Self::Words(count) => Cell::text(locale.words(own, *count)),
            Self::Sentence => Cell::text(locale.sentence(own)),
            Self::IpAddress => {
                let network = own.pick(NETWORKS);
                Cell::text(format!("{network}.{}", own.between(1, 254)))
            }
            Self::Url => {
                let domain = own.pick(DOMAINS);
                let (page, number) = (own.pick(PAGES), own.between(1, 9999));
                Cell::text(format!("https://{domain}/{page}/{number}"))
            }
            Self::Pattern(pattern) => Cell::Text(pattern.create(own)?),
        })
    }
}

/// The first part of the path in an invented URL.
const PAGES: &[&str] = &[
    "articles", "events", "guides", "news", "orders", "products", "reports", "users",
];

/// Divides a type into its name and its setting.
fn split(text: &str) -> Option<(&'static str, &str)> {
    NAMES.iter().find_map(|name| {
        let (start, rest) = text.split_at_checked(name.len())?;
        let ends = rest.is_empty() || rest.starts_with(char::is_whitespace);
        (start.eq_ignore_ascii_case(name) && ends).then(|| (*name, rest.trim()))
    })
}

/// Reads a range such as `1..100`.
fn range<T: PartialOrd>(
    text: &str,
    example: &str,
    read: impl Fn(&str) -> Option<T>,
) -> Result<(T, T), Problem> {
    let values = text.split_once("..");
    let values = values.and_then(|(low, high)| Some((read(low.trim())?, read(high.trim())?)));
    match values {
        Some((low, high)) if low <= high => Ok((low, high)),
        Some(_) => Err(
            Problem::new(format!("The start of the range {text} is after its end."))
                .hint("Exchange the two values."),
        ),
        None => Err(Problem::new(format!("The range {text} is not valid."))
            .hint(format!("Write two values, such as {example}."))),
    }
}

fn decimal(text: &str) -> Result<Kind, Problem> {
    let decimals = |text: &str| text.trim().split_once('.').map_or(0, |(_, end)| end.len());
    let digits = text
        .split_once("..")
        .map_or(0, |(low, high)| decimals(low).max(decimals(high)));
    if digits > MOST_DECIMALS {
        return Err(Problem::new(format!(
            "The range {text} has more than {MOST_DECIMALS} digits after a decimal point."
        ))
        .hint("Remove some digits."));
    }
    let digits = digits.max(FEWEST_DECIMALS);
    let read = |text: &str| {
        if !is_number(text) || text.contains(['e', 'E']) {
            return None;
        }
        let (whole, end) = text.split_once('.').unwrap_or((text, ""));
        format!("{whole}{end:0<digits$}").parse::<i64>().ok()
    };
    let (low, high) = range(text, DECIMALS, read)?;
    Ok(Kind::Decimal(low, high, digits))
}

/// Writes a whole number with a decimal point.
fn scaled(number: i64, digits: usize) -> String {
    let sign = if number < 0 { "-" } else { "" };
    let text = format!("{:0>width$}", number.unsigned_abs(), width = digits + 1);
    let (whole, end) = text.split_at(text.len() - digits);
    format!("{sign}{whole}.{end}")
}

/// Reads a range of dates, and returns the first day and the number of days after it.
fn dates(text: &str) -> Result<(Date, i64), Problem> {
    let read = |text: &str| {
        let is_date =
            text.len() == "2026-01-01".len() && text.starts_with(|c: char| c.is_ascii_digit());
        text.parse::<Date>().ok().filter(|_| is_date)
    };
    let (first, last) = range(text, DATES, read)?;
    let days = first.duration_until(last).as_hours() / 24;
    Ok((first, days))
}

fn day(first: Date, days: i64) -> Date {
    // The day is not after the last day of the range, so it exists.
    first.saturating_add(days.days())
}

fn time(second: i64) -> String {
    let (minute, hour) = (second / 60, second / 3600);
    format!("{hour:02}:{:02}:{:02}", minute % 60, second % 60)
}

fn choice(text: &str) -> Result<Kind, Problem> {
    let values: Vec<_> = text
        .split('|')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .collect();
    if values.is_empty() {
        return Err(Problem::new("The type choice has no value.")
            .hint("Write the values after choice, such as choice red|green|blue."));
    }
    let are_numbers = values.iter().all(|value| is_number(value));
    let cell = |value: &str| {
        if are_numbers {
            Cell::number(value)
        } else {
            Cell::text(value)
        }
    };
    Ok(Kind::Choice(values.into_iter().map(cell).collect()))
}

fn words(text: &str) -> Result<Kind, Problem> {
    let count = if text.is_empty() {
        Some(WORDS)
    } else {
        text.parse().ok()
    };
    match count.filter(|count| (1..=MOST_WORDS).contains(count)) {
        Some(count) => Ok(Kind::Words(count)),
        None => Err(
            Problem::new(format!("The type words cannot create {text} words.")).hint(format!(
                "Write a number from 1 to {MOST_WORDS}, such as words 3."
            )),
        ),
    }
}

/// Writes random bits as a UUID of version 4 with the layout of RFC 9562.
fn uuid(bits: u128) -> String {
    const VERSION: u128 = 0xF << 76;
    const VARIANT: u128 = 0b11 << 62;
    let bits = bits & !VERSION & !VARIANT | 4 << 76 | 0b10 << 62;
    let hex = format!("{bits:032x}");
    let parts = [
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..],
    ];
    parts.join("-")
}

#[cfg(test)]
#[path = "kinds_tests.rs"]
mod tests;
