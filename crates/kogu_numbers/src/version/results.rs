//! The results of the modes.

use std::cmp::Ordering;

use kogu_tool::{
    Cell, Column, Control, Fact, Language, Problem, Report, Table, Text, Tone, format,
};
use semver::Version;

use super::{
    next, parse,
    range::{Match, Range},
};
use crate::word::trim;

/// The most rows of a table.
const ROW_LIMIT: usize = 100_000;
/// The number of lines between two checks for a cancellation.
const CHECK_INTERVAL: usize = 1000;

/// Returns the parts of a version, and the versions that can follow it.
pub(super) fn describe(version: &Version) -> Report {
    let release = release(version);
    let mut report = Report::new();
    report = if !version.pre.is_empty() {
        report.note(
            Tone::Plain,
            format!("{version} is a pre-release of {release}."),
        )
    } else if version.major == 0 {
        let text = "The major version 0 is for the first development. Each release can contain a \
                    breaking change.";
        report.note(Tone::Plain, text)
    } else {
        report.note(Tone::Plain, format!("{version} is a release."))
    };
    if is_date(version) && !version.pre.is_empty() {
        let text = format!(
            "The version looks like a date with a counter. SemVer reads the counter as a \
             pre-release, so {version} is before {release}, and most ranges do not select it."
        );
        report = report.note(Tone::Caution, text);
    }
    let mut parts = vec![
        Fact::new("Major", version.major.to_string()),
        Fact::new("Minor", version.minor.to_string()),
        Fact::new("Patch", version.patch.to_string()),
    ];
    if !version.pre.is_empty() {
        parts.push(Fact::new("Pre-release", version.pre.as_str()));
    }
    if !version.build.is_empty() {
        let fact = Fact::new("Build", version.build.as_str());
        parts.push(fact.note("has no effect on the order"));
    }
    let next = next::all(version).into_iter();
    let next = next.map(|(name, version)| Fact::new(name, version.to_string()));
    report
        .facts("Parts", parts)
        .facts("Next versions", next.collect())
}

fn release(version: &Version) -> Version {
    Version::new(version.major, version.minor, version.patch)
}

/// Returns whether the numbers are a year, a month, and a day.
fn is_date(version: &Version) -> bool {
    (1990..2200).contains(&version.major)
        && (1..=12).contains(&version.minor)
        && version.patch <= 31
}

/// Returns the order of two versions, and the largest change between them.
pub(super) fn compare(first: &Version, second: &Version) -> Report {
    let order = first.cmp_precedence(second);
    let (text, sign) = match order {
        Ordering::Less => (format!("{first} is before {second}."), '<'),
        Ordering::Greater => (format!("{first} is after {second}."), '>'),
        Ordering::Equal if first == second => ("Both versions are equal.".to_owned(), '='),
        Ordering::Equal => (
            "Both versions have the same order, because SemVer ignores the build.".to_owned(),
            '=',
        ),
    };
    let (older, newer) = if order == Ordering::Greater {
        (second, first)
    } else {
        (first, second)
    };
    let change = if older.major != newer.major {
        "Major"
    } else if older.minor != newer.minor {
        "Minor"
    } else if older.patch != newer.patch {
        "Patch"
    } else if older.pre != newer.pre {
        "Pre-release"
    } else if older.build != newer.build {
        "Build"
    } else {
        "None"
    };
    let reason = if matches!(change, "Build" | "None") {
        None
    } else if !older.pre.is_empty() || !newer.pre.is_empty() {
        Some("A pre-release can change without a rule.")
    } else if change == "Major" {
        Some("The major version is different.")
    } else if older.major == 0 && change == "Minor" {
        Some("The major version is 0, and the minor version is different.")
    } else if older.major == 0 && older.minor == 0 {
        Some("The major and the minor version are 0.")
    } else {
        None
    };
    let breaking = match reason {
        Some(reason) => Fact::new("Breaking changes", "Possible")
            .tone(Tone::Caution)
            .note(reason),
        None => Fact::new("Breaking changes", "Not expected"),
    };
    Report::new().note(Tone::Plain, text).facts(
        "Comparison",
        vec![
            Fact::new("Order", format!("{first} {sign} {second}")),
            Fact::new("Change", change),
            breaking,
        ],
    )
}

/// A line of a list with its number and its version.
struct Line<'a> {
    number: usize,
    text: &'a str,
    version: Result<Version, Problem>,
}

/// Reads all lines that are not empty.
fn lines<'a>(list: &'a str, control: &Control) -> Result<Vec<Line<'a>>, Problem> {
    let mut lines = Vec::new();
    for (index, text) in list.lines().enumerate() {
        if index % CHECK_INTERVAL == 0 {
            control.check()?;
        }
        let text = trim(text);
        if !text.is_empty() {
            lines.push(Line {
                number: index + 1,
                text,
                version: parse::read(text),
            });
        }
    }
    if lines.is_empty() {
        return Err(Problem::new("The list has no versions.")
            .hint("Type one version per line.")
            .in_field("versions"));
    }
    Ok(lines)
}

/// Adds a table, and a sentence if the table is not complete.
fn push_table(mut report: Report, mut table: Table) -> Report {
    let rows = table.rows.len();
    if rows > ROW_LIMIT {
        table.rows.truncate(ROW_LIMIT);
        let text = format!(
            "The table shows the first {} of {}.",
            format::number(ROW_LIMIT as u64),
            format::count(rows, "row")
        );
        report = report.note(Tone::Caution, text);
    }
    report.with(table)
}

/// Tests each version of a list with a range.
///
/// # Errors
///
/// Returns a problem if the list is empty, or if the user canceled the tool.
pub(super) fn range(range: &Range, list: &str, control: &Control) -> Result<Report, Problem> {
    let lines = lines(list, control)?;
    let mut rows = Vec::with_capacity(lines.len());
    let mut highest: Option<&Version> = None;
    let (mut matches, mut versions) = (0, 0);
    for (index, line) in lines.iter().enumerate() {
        if index % CHECK_INTERVAL == 0 {
            control.check()?;
        }
        let result = match &line.version {
            Err(_) => Cell::from("Not a version").tone(Tone::Caution),
            Ok(version) => {
                versions += 1;
                match range.test(version) {
                    Match::Yes => {
                        matches += 1;
                        if highest.is_none_or(|highest| highest.cmp_precedence(version).is_lt()) {
                            highest = Some(version);
                        }
                        Cell::from("Yes").tone(Tone::Good)
                    }
                    Match::No => Cell::from("No"),
                    Match::PreRelease => {
                        Cell::from("No, the range does not select the pre-release")
                    }
                }
            }
        };
        rows.push(vec![Cell::from(line.text), result]);
    }
    let text = format!(
        "The range matches {} of {}.",
        format::number(matches),
        format::count(versions, "version")
    );
    let mut facts = Vec::new();
    if let Some(meaning) = range.meaning() {
        facts.push(Fact::new("Meaning", meaning));
    }
    if let Some(highest) = highest {
        facts.push(Fact::new("Highest match", highest.to_string()));
    }
    let mut report = Report::new().note(Tone::Plain, text);
    if !facts.is_empty() {
        report = report.facts("Range", facts);
    }
    let table = Table {
        title: "Versions".to_owned(),
        columns: vec![Column::code("Version"), Column::new("In the range")],
        rows,
    };
    Ok(push_table(report, table))
}

/// Sorts a list by the precedence of the versions.
///
/// # Errors
///
/// Returns a problem if the list is empty, or if the user canceled the tool.
pub(super) fn sort(list: &str, is_descending: bool, control: &Control) -> Result<Report, Problem> {
    let mut versions = Vec::new();
    let mut unread = Vec::new();
    for line in lines(list, control)? {
        match line.version {
            Ok(version) => versions.push((version, line.text)),
            Err(problem) => unread.push(vec![
                Cell::ordered(line.number.to_string(), line.number as f64),
                line.text.into(),
                problem.message.into(),
            ]),
        }
    }
    // Two versions that differ in their builds keep the order of the source.
    versions.sort_by(|(first, _), (second, _)| {
        let order = first.cmp_precedence(second);
        if is_descending {
            order.reverse()
        } else {
            order
        }
    });
    let mut report = Report::new();
    if !unread.is_empty() {
        let text = format!(
            "The tool cannot read {}. The last table shows the reasons.",
            format::count(unread.len(), "line")
        );
        report = report.note(Tone::Caution, text);
    }
    if !versions.is_empty() {
        let sorted: Vec<_> = versions.iter().map(|(_, text)| *text).collect();
        report.push(Text::new(
            "Sorted versions",
            sorted.join("\n"),
            Language::Plain,
            "versions",
        ));
        let highest = |is_release: bool| {
            let versions = versions.iter().map(|(version, _)| version);
            let versions = versions.filter(|version| !is_release || version.pre.is_empty());
            versions.max_by(|first, second| first.cmp_precedence(second))
        };
        let mut facts = vec![Fact::new("Versions", format::number(versions.len() as u64))];
        for (name, version) in [
            ("Highest version", highest(false)),
            ("Highest release", highest(true)),
        ] {
            facts.extend(version.map(|version| Fact::new(name, version.to_string())));
        }
        report = report.facts("", facts);
    }
    if !unread.is_empty() {
        let table = Table {
            title: "Lines without a version".to_owned(),
            columns: vec![
                Column::number("Line"),
                Column::code("Text"),
                Column::new("Reason"),
            ],
            rows: unread,
        };
        report = push_table(report, table);
    }
    Ok(report)
}
