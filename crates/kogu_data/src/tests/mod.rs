//! Tests that run the tool as the window does.

mod compare;
mod convert;

mod format;
mod query;
mod recognize;
mod schema;
mod types;

use kogu_tool::{Input, Part, Problem, Report, Tone, testing};

use crate::{tool::StructuredData, tools};

#[test]
fn all_tools_follow_the_rules() {
    testing::check(&tools());
}

fn run(input: Input) -> Result<Report, Problem> {
    testing::run(&StructuredData, input)
}

/// Returns the sentences of a report with their meaning.
fn notes(report: &Report) -> Vec<(Tone, &str)> {
    let notes = report.parts.iter().filter_map(|part| match part {
        Part::Note(note) => Some((note.tone, note.text.as_str())),
        _ => None,
    });
    notes.collect()
}
