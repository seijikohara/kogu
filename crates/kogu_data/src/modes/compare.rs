//! Compares two texts by their values.

use kogu_tool::{Cell, Column, Control, Note, Problem, Report, Table, Tone, format as texts};

use super::{subject, with_notes};
use crate::{
    compare::{Change, Differences, MAX_DIFFERENCES, compare},
    document::{Source, caution, plain, read},
    format::Format,
    xml,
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
    let in_other = |problem: Problem| {
        if problem.is_canceled() {
            problem
        } else {
            problem.in_field(other)
        }
    };
    if left.format == Format::Xml && right.format == Format::Xml {
        let left_tree = xml::read(&left.text, control)?;
        let right_tree = xml::read(&right.text, control).map_err(in_other)?;
        let differences = xml::compare(&left_tree, &right_tree, control)?;
        let notes = uncompared(&left_tree, &right_tree);
        if differences.counts == [0; 3] && !notes.is_empty() {
            let conclusion = "The compared values are the same, but other parts of the contents \
                              are different.";
            let report = Report::new().note(Tone::Caution, conclusion);
            return Ok(notes.into_iter().fold(report, Report::with));
        }
        return Ok(report(differences, notes, left.format, right.format));
    }
    let left_values = read(left, control)?;
    let right_values = read(right, control).map_err(in_other)?;
    let mut notes = Vec::new();
    for (side, source, values) in [
        ("left", left, &left_values),
        ("right", right, &right_values),
    ] {
        for mut note in values.notes(&source.text, false) {
            note.text = format!("On the {side}: {}", note.text);
            notes.push(note);
        }
        for text in ignored(&values.lost) {
            notes.push(caution(format!("On the {side}: {text}")));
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
    Ok(report(differences, notes, left.format, right.format))
}

/// Returns cautions about the different parts of two XML texts that the comparison ignores.
fn uncompared(left: &xml::Tree, right: &xml::Tree) -> Vec<Note> {
    let mut notes = Vec::new();
    if !xml::has_same_doctype(left, right) {
        notes.push(caution(
            "The document type declarations are different. The comparison ignores them, so an \
             entity can have another text.",
        ));
    }
    if !xml::has_same_instructions(left, right) {
        notes.push(caution(
            "The processing instructions are different. The comparison ignores them.",
        ));
    }
    notes
}

/// Returns sentences about the parts of XML that the values do not contain.
fn ignored(lost: &xml::Lost) -> Vec<String> {
    let mut texts = Vec::new();
    if lost.unordered > 0 {
        let subject = subject(lost.unordered, "element", "has", "have");
        texts.push(format!(
            "{subject} elements with different names in a mixed order. The comparison ignores the \
             order."
        ));
    }
    if lost.mixed > 0 {
        let subject = subject(lost.mixed, "element", "has", "have");
        texts.push(format!(
            "{subject} a text between other elements. The comparison ignores the place of the text."
        ));
    }
    texts
}

/// Creates the report with a conclusion and a table.
fn report(differences: Differences, mut notes: Vec<Note>, left: Format, right: Format) -> Report {
    let total: usize = differences.counts.iter().sum();
    if total == 0 {
        let report = Report::new().note(Tone::Good, same(left, right));
        return with_notes(notes, report);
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
    report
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
