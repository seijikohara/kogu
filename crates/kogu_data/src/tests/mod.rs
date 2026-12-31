//! Tests that run the tool as the window does.

mod compare;
mod convert;

mod format;
mod query;
mod recognize;
mod schema;
mod types;

use kogu_tool::{Control, Input, Part, Problem, Report, Tone, Tool, testing};

use crate::{tool::StructuredData, tools};

#[test]
fn all_tools_follow_the_rules() {
    testing::check(&tools());
}

#[test]
fn each_mode_stops_after_the_user_cancels() {
    let control = Control::default();
    control.cancel();
    for mode in StructuredData.modes() {
        for source in ["{\"a\":[1]}", "a: [1]\n", "<a><b/></a>", "[a]\nb = 1\n"] {
            let query = if source.starts_with('<') { "/a" } else { "$.a" };
            let input = Input::new(mode.id)
                .with("source", source)
                .with("other", source)
                .with("query", query);
            let input = testing::complete(&StructuredData, input);
            let problem = StructuredData.run(&input, &control).unwrap_err();
            assert!(problem.is_canceled(), "{} {source}", mode.id);
        }
    }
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
