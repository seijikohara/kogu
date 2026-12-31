//! The modes of the tool.

pub mod compare;
pub mod convert;
pub mod format;
pub mod query;
pub mod schema;
pub mod types;

use kogu_tool::{Language, Note, Part, Report, Text, Tone, format as texts};

use crate::output::{MAX_TEXT, Output};

/// Adds a text to a report. A caution before the text tells that its end is missing.
fn add_text(
    report: &mut Report,
    title: &str,
    output: Output,
    language: Language,
    name: &'static str,
) {
    if output.is_full {
        let limit = texts::bytes(MAX_TEXT as u64);
        report.push(Note {
            tone: Tone::Caution,
            text: format!("The result has more than {limit}. Its end is missing."),
        });
    }
    report.push(Text::new(title, output.text, language, name));
}

/// Creates a report with the cautions first and with all other sentences at the end.
fn with_notes(notes: Vec<Note>, body: Report) -> Report {
    let (cautions, others): (Vec<_>, Vec<_>) =
        notes.into_iter().partition(|note| note.tone != Tone::Plain);
    let parts = cautions
        .into_iter()
        .map(Part::Note)
        .chain(body.parts)
        .chain(others.into_iter().map(Part::Note));
    Report {
        parts: parts.collect(),
    }
}

/// Returns the subject of a sentence, such as `1 tag has` or `2 tags have`.
fn subject(count: usize, noun: &str, one: &str, many: &str) -> String {
    let verb = if count == 1 { one } else { many };
    format!("{} {verb}", texts::count(count, noun))
}
