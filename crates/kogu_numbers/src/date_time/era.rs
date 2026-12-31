//! The eras of the Japanese calendar.

use jiff::civil::Date;
use kogu_tool::Problem;

use super::civil::{self, Civil};

/// An era, and its first day.
struct Era {
    name: &'static str,
    letter: char,
    start: Date,
}

/// The eras from the last one to the first one. The first days are from the law of each
/// era. Meiji started on 25 January 1868 in the Gregorian calendar.
const ERAS: [Era; 5] = [
    Era::new("令和", 'R', Date::constant(2019, 5, 1)),
    Era::new("平成", 'H', Date::constant(1989, 1, 8)),
    Era::new("昭和", 'S', Date::constant(1926, 12, 25)),
    Era::new("大正", 'T', Date::constant(1912, 7, 30)),
    Era::new("明治", 'M', Date::constant(1868, 1, 25)),
];

/// The day on which Japan started to use the Gregorian calendar.
const FIRST_DAY: Date = Date::constant(1873, 1, 1);

impl Era {
    const fn new(name: &'static str, letter: char, start: Date) -> Self {
        Self {
            name,
            letter,
            start,
        }
    }
}

/// Returns a date in the Japanese calendar in its long and its short form, such as
/// `令和8年12月31日` and `R8.12.31`. `None` means that Japan used another calendar.
pub(super) fn write(date: Date) -> Option<(String, String)> {
    if date < FIRST_DAY {
        return None;
    }
    let era = ERAS.iter().find(|era| date >= era.start)?;
    let year = date.year() - era.start.year() + 1;
    let (month, day) = (date.month(), date.day());
    let name = if year == 1 {
        "元".to_owned()
    } else {
        year.to_string()
    };
    Some((
        format!("{}{name}年{month}月{day}日", era.name),
        format!("{}{year}.{month}.{day}", era.letter),
    ))
}

/// Reads a date with an era or with the Japanese characters for the year, the month, and
/// the day. `None` means that the text has another form.
///
/// # Errors
///
/// Returns a problem if the date does not exist.
pub(super) fn read(text: &str) -> Result<Option<Civil>, Problem> {
    let era = ERAS.iter().find_map(|era| {
        let rest = text.strip_prefix(era.name).or_else(|| {
            let rest = text.strip_prefix([era.letter, era.letter.to_ascii_lowercase()])?;
            rest.starts_with(|c: char| c.is_ascii_digit())
                .then_some(rest)
        })?;
        Some((era, rest.trim_start()))
    });
    let rest = era.as_ref().map_or(text, |(_, rest)| rest);
    if era.is_none() && !text.contains('年') {
        return Ok(None);
    }
    let Some((year, month, day, rest)) = numbers(rest) else {
        return Ok(None);
    };
    let year = match &era {
        Some((era, _)) => year.saturating_add(era.start.year() - 1),
        None => year,
    };
    let date = civil::date(year, month, day)?;
    let rest = match (rest.starts_with(['(', '（']), rest.find([')', '）'])) {
        // The weekday follows the date in parentheses.
        (true, Some(end)) => rest[end..].trim_start_matches([')', '）']),
        _ => rest,
    };
    let Some(time) = civil::time(rest)? else {
        return Ok(None);
    };
    let mut civil = Civil::new(date, time);
    if let Some((era, _)) = era {
        if date < FIRST_DAY {
            return Err(
                Problem::new("Japan did not use the Gregorian calendar before 1873.")
                    .hint("Type the date in the Gregorian calendar."),
            );
        }
        let present = write(date).map(|(long, _)| long).unwrap_or_default();
        if !present.starts_with(era.name) {
            civil.caution = Some(format!(
                "The era {} does not contain the day. The usual name is {present}.",
                era.name
            ));
        }
    }
    Ok(Some(civil))
}

/// Reads the year, the month, and the day, and returns the text after them.
fn numbers(text: &str) -> Option<(i16, i8, i8, &str)> {
    let (year, rest) = match text.strip_prefix('元') {
        Some(rest) => (1, rest),
        None => civil::number(text, 4)?,
    };
    let rest = rest.strip_prefix(['年', '.', '/', '-'])?.trim_start();
    let (month, rest) = civil::number(rest, 2)?;
    let rest = rest.strip_prefix(['月', '.', '/', '-'])?.trim_start();
    let (day, rest) = civil::number(rest, 2)?;
    let rest = rest.strip_prefix('日').unwrap_or(rest).trim_start();
    Some((year, month, day, rest))
}
