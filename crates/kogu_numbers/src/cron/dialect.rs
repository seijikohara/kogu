//! The forms of cron expressions.

use kogu_tool::Choice;

use super::unit::{Unit, is_name};
use crate::word::Word;

/// A form of cron expressions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Dialect {
    /// 5 fields, as in a crontab, in Kubernetes, and in GitHub Actions.
    Unix,
    /// 6 fields. The first one is the second.
    Seconds,
    /// 6 or 7 fields of the Java library Quartz.
    Quartz,
    /// 6 fields of Amazon EventBridge. The last one is the year.
    Aws,
}

impl Dialect {
    pub(super) const ALL: [Self; 4] = [Self::Unix, Self::Seconds, Self::Quartz, Self::Aws];

    pub(super) const fn choice(self) -> Choice {
        match self {
            Self::Unix => Choice::new("unix", "Unix"),
            Self::Seconds => Choice::new("seconds", "With seconds"),
            Self::Quartz => Choice::new("quartz", "Quartz"),
            Self::Aws => Choice::new("aws", "AWS"),
        }
    }

    pub(super) fn from_id(id: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|dialect| dialect.choice().id == id)
    }

    /// Returns whether the form has `L`, `W`, and `#`, and needs a question mark.
    pub(super) const fn has_specials(self) -> bool {
        matches!(self, Self::Quartz | Self::Aws)
    }

    /// Returns the fields in their order. The year of Quartz is optional.
    pub(super) const fn units(self) -> &'static [Unit] {
        const ALL: &[Unit] = &[
            Unit::Second,
            Unit::Minute,
            Unit::Hour,
            Unit::Day,
            Unit::Month,
            Unit::Weekday,
            Unit::Year,
        ];
        let (_, without_second) = ALL.split_at(1);
        match self {
            Self::Unix => without_second.split_at(5).0,
            Self::Seconds => ALL.split_at(6).0,
            Self::Quartz => ALL,
            Self::Aws => without_second,
        }
    }

    /// Returns the form that fits to the words of an expression.
    pub(super) fn detect(words: &[Word<'_>]) -> Self {
        let has_command = words.get(5).is_some_and(|word| !is_field(word.text));
        match words {
            _ if words.len() < 6 || has_command => Self::Unix,
            [.., last] if words.len() == 6 && is_year(last.text) => Self::Aws,
            _ if words.len() == 6 && !words.iter().any(|word| is_special(word.text)) => {
                Self::Seconds
            }
            _ => Self::Quartz,
        }
    }
}

/// Returns whether a word can be a field, and not the start of a command.
pub(super) fn is_field(word: &str) -> bool {
    word.split(|c: char| c.is_ascii_digit() || "*/,-?#".contains(c))
        .all(|name| {
            let is_letter = matches!(name, "" | "L" | "W" | "LW");
            let is_upper = name.len() >= 3 && name.bytes().all(|c| c.is_ascii_uppercase());
            is_letter || is_upper || is_name(name)
        })
}

fn is_year(word: &str) -> bool {
    let first = word.split(['-', ',', '/']).next().unwrap_or(word);
    first.len() == 4 && first.bytes().all(|c| c.is_ascii_digit())
}

/// Returns whether a word contains a sign that only Quartz and AWS have.
fn is_special(word: &str) -> bool {
    word.contains(['?', '#'])
        || word.split(',').any(|part| {
            part == "L"
                || part == "LW"
                || part.starts_with("L-")
                || part.ends_with('L') && !part.eq_ignore_ascii_case("JUL")
                || part.ends_with('W') && part.starts_with(|c: char| c.is_ascii_digit())
        })
}
