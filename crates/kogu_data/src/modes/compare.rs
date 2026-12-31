//! Compares two texts by their values.

use kogu_tool::{Cell, Column, Control, Problem, Report, Table, Tone, format as texts};

use super::with_notes;
use crate::{
    compare::{Change, MAX_DIFFERENCES, compare},
    document::{Source, caution, plain, read},
    format::Format,
};

/// Compares two texts. The formats can be different.
///
/// # Errors
///
/// Returns a problem with the place of the first error. The problem of the second text
/// belongs to the field `other`.
pub fn run(
    left: &Source,
    right: &Source,
    other: &'static str,
    control: &Control,
) -> Result<Report, Problem> {
    let left_values = read(left, control)?;
    let right_values = read(right, control).map_err(|problem| {
        if problem.is_canceled() {
            problem
        } else {
            problem.in_field(other)
        }
    })?;
    let mut notes = Vec::new();
    for (side, source, values) in [
        ("left", left, &left_values),
        ("right", right, &right_values),
    ] {
        for mut note in values.notes(&source.text, false) {
            note.text = format!("On the {side}: {}", note.text);
            notes.push(note);
        }
    }
    let is_xml = [left, right].map(|source| source.format == Format::Xml);
    let ignores_types = is_xml[0] != is_xml[1];
    if ignores_types {
        notes.push(plain(
            "XML has no types, so the comparison uses the texts of the values.",
        ));
    }
    let (left_root, right_root) = (left_values.into_root(), right_values.into_root());
    let differences = compare(&left_root, &right_root, ignores_types, control)?;
    let total: usize = differences.counts.iter().sum();
    if total == 0 {
        let report = Report::new().note(Tone::Good, same(left.format, right.format));
        return Ok(with_notes(notes, report));
    }
    if total > differences.items.len() {
        let limit = texts::number(MAX_DIFFERENCES as u64);
        notes.push(plain(format!(
            "The table has only the first {limit} differences."
        )));
    }
    let [changed, added, removed] = differences.counts;
    let counts = [(changed, "changed"), (added, "added"), (removed, "removed")];
    let counts: Vec<_> = counts
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, name)| format!("{} {name}", texts::number(count as u64)))
        .collect();
    let conclusion = format!(
        "{}: {}.",
        texts::count(total, "difference"),
        counts.join(", ")
    );
    let rows = differences.items.into_iter().map(|item| {
        let (name, tone) = match item.change {
            Change::Changed => ("Changed", Tone::Caution),
            Change::Added => ("Added", Tone::Good),
            Change::Removed => ("Removed", Tone::Bad),
        };
        vec![
            Cell::from(item.location),
            Cell::from(item.left),
            Cell::from(item.right),
            Cell::from(name).tone(tone),
        ]
    });
    let table = Table {
        title: "Differences".to_owned(),
        columns: vec![
            Column::code("Location"),
            Column::code("Left"),
            Column::code("Right"),
            Column::new("Change"),
        ],
        rows: rows.collect(),
    };
    let mut report = with_notes(notes, Report::new().with(table));
    // The conclusion is the first sentence, before all cautions.
    report.parts.insert(0, caution(conclusion).into());
    Ok(report)
}

fn same(left: Format, right: Format) -> String {
    if left == right {
        "Both contents have the same values.".to_owned()
    } else {
        format!(
            "The {} content and the {} content have the same values.",
            left.name(),
            right.name()
        )
    }
}
