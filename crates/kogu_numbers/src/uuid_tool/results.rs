//! The results for identifiers that the user reads.

use jiff::{Timestamp, tz::TimeZone};
use kogu_tool::{Cell, Column, Control, Fact, Problem, Report, Table, Tone, format};
use uuid::Uuid;

use super::read::Identifier;
use crate::{
    clock::Clock,
    word::{self, Word},
};

/// The most rows of the table.
const ROW_LIMIT: usize = 100_000;
/// The number of lines between two checks for a cancellation.
const CHECK_INTERVAL: usize = 1000;
/// The bit that marks a node as an address without a network card.
const MULTICAST: u8 = 1;

/// Explains one identifier, or a list of them.
///
/// # Errors
///
/// Returns a problem if the text contains no identifier, or if the user canceled the tool.
pub(super) fn read(source: &str, clock: &Clock, control: &Control) -> Result<Report, Problem> {
    let lines = source.lines().map(word::trim);
    let mut lines = lines.filter(|line| !line.is_empty());
    let Some(first) = lines.next() else {
        return Err(Problem::new("The text has no identifier.").hint("Type one value per line."));
    };
    let Some(second) = lines.next() else {
        let whole = Word::trimmed(source);
        let identifier = Identifier::read(first).ok_or_else(|| {
            whole
                .problem("The text is not a UUID, a ULID, or a Nano ID.")
                .hint("Paste the complete value.")
        })?;
        return Ok(Report::new().facts("", describe(identifier, clock)));
    };
    let mut rows = Vec::new();
    let (mut count, mut unknown) = (0, 0);
    for line in [first, second].into_iter().chain(lines) {
        if count % CHECK_INTERVAL == 0 {
            control.check()?;
        }
        count += 1;
        if count > ROW_LIMIT {
            continue;
        }
        let identifier = Identifier::read(line);
        unknown += usize::from(identifier.is_none());
        rows.push(row(line, identifier, clock));
    }
    let mut report = Report::new();
    if count > ROW_LIMIT {
        let text = format!(
            "The table shows the first {} of {}.",
            format::number(ROW_LIMIT as u64),
            format::count(count, "line")
        );
        report = report.note(Tone::Caution, text);
    }
    if unknown > 0 {
        let text = format!(
            "The tool does not recognize {}.",
            format::count(unknown, "line")
        );
        report = report.note(Tone::Caution, text);
    }
    Ok(report.with(Table {
        title: "Identifiers".to_owned(),
        columns: vec![
            Column::code("Value"),
            Column::new("Kind"),
            Column::code("Time"),
            Column::code("Time in UTC"),
            Column::number("Clock sequence"),
            Column::new("Variant"),
        ],
        rows,
    }))
}

fn local(time: Timestamp, clock: &Clock) -> String {
    let time = time.to_zoned_datetime(clock.zone.clone());
    time.strftime("%Y-%m-%d %H:%M:%S%.f %:z").to_string()
}

fn utc(time: Timestamp) -> String {
    let time = time.to_zoned_datetime(TimeZone::UTC);
    time.strftime("%Y-%m-%d %H:%M:%S%.f").to_string()
}

fn row(line: &str, identifier: Option<Identifier>, clock: &Clock) -> Vec<Cell> {
    let value = line.trim_matches(|c: char| "\"',".contains(c)).to_owned();
    let Some(identifier) = identifier else {
        let mut row = vec![
            value.into(),
            Cell::from("Not an identifier").tone(Tone::Caution),
        ];
        row.resize(6, Cell::default());
        return row;
    };
    let time = |text: &dyn Fn(Timestamp) -> String| match identifier.time() {
        Some(time) => Cell::ordered(text(time), time.as_millisecond() as f64),
        None => Cell::default(),
    };
    let sequence = identifier.sequence().map(|(sequence, _)| {
        let order = f64::from(sequence);
        Cell::ordered(sequence.to_string(), order)
    });
    vec![
        value.into(),
        identifier.kind().into(),
        time(&|time| local(time, clock)),
        time(&utc),
        sequence.unwrap_or_default(),
        identifier.variant().unwrap_or_default().into(),
    ]
}

fn describe(identifier: Identifier, clock: &Clock) -> Vec<Fact> {
    let mut facts = vec![Fact::new("Kind", identifier.kind())];
    if let Some(time) = identifier.time() {
        facts.push(Fact::new("Time", local(time, clock)).note(clock.distance(time)));
        facts.push(Fact::new("Time in UTC", utc(time)));
    }
    if let Some((sequence, node)) = identifier.sequence() {
        facts.push(Fact::new("Clock sequence", sequence.to_string()));
        let text: Vec<_> = node.iter().map(|byte| format!("{byte:02x}")).collect();
        let fact = Fact::new("Node", text.join(":"));
        facts.push(if node[0] & MULTICAST == 0 {
            fact.tone(Tone::Caution)
                .note("can be the address of a network card")
        } else {
            fact.note("random, and not the address of a network card")
        });
    }
    if let Some(variant) = identifier.variant() {
        facts.push(Fact::new("Variant", variant));
    }
    match identifier {
        Identifier::Uuid(value) => {
            facts.push(Fact::new("Standard form", value.hyphenated().to_string()));
        }
        Identifier::Ulid(value) => {
            let value = Uuid::from_u128(value).hyphenated().to_string();
            facts.push(Fact::new("As a UUID", value).note("the same 128 bits"));
        }
        Identifier::Nano => {}
    }
    facts
}
