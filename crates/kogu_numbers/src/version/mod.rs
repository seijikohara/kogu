//! The tool for semantic versions.

mod next;
mod npm;
mod parse;
mod range;
mod results;
#[cfg(test)]
mod tests;

use kogu_tool::{
    Choice, Clip, Confidence, Control, Field, Group, Info, Input, Language, Problem, Recognition,
    Report, Tool,
};
use range::Range;

static INFO: Info = Info {
    id: "version",
    name: "Version",
    summary: "Read, compare, and sort semantic versions",
    group: Group::Numbers,
    keywords: &["semver", "range", "npm", "cargo", "release"],
    icon: "tag",
    contacts: None,
};

const READ: &str = "read";
const COMPARE: &str = "compare";
const RANGE: &str = "range";
const SORT: &str = "sort";
const MODES: &[Choice] = &[
    Choice::new(READ, "Read"),
    Choice::new(COMPARE, "Compare"),
    Choice::new(RANGE, "Range"),
    Choice::new(SORT, "Sort"),
];
const NPM: &str = "npm";
const CARGO: &str = "cargo";
const DIALECTS: &[Choice] = &[Choice::new(NPM, "npm"), Choice::new(CARGO, "Cargo")];
const DESCENDING: &str = "descending";
const ORDERS: &[Choice] = &[
    Choice::new("ascending", "Lowest first"),
    Choice::new(DESCENDING, "Highest first"),
];

/// The longest text that the start page reads as a version.
const RECOGNIZED_LENGTH: usize = 64;

/// Reads, compares, and sorts semantic versions.
#[derive(Debug)]
pub(crate) struct Version;

impl Tool for Version {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn modes(&self) -> &'static [Choice] {
        MODES
    }

    fn fields(&self, input: &Input) -> Vec<Field> {
        let versions =
            || Field::text("versions", "Versions", Language::Plain).hint("One version per line");
        let source = || Field::line("source", "Version").hint("Such as 1.2.3-rc.1");
        match input.mode() {
            COMPARE => vec![
                source(),
                Field::line("other", "Other version").hint("Such as 2.0.0"),
            ],
            RANGE => vec![
                Field::line("range", "Range").hint("Such as ^1.2.3"),
                Field::choice("dialect", "Format", DIALECTS),
                versions(),
            ],
            SORT => vec![versions(), Field::choice("order", "Order", ORDERS)],
            _ => vec![source()],
        }
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        let read =
            |id: &'static str| parse::read(input.text(id)).map_err(|problem| problem.in_field(id));
        match input.mode() {
            COMPARE => Ok(results::compare(&read("source")?, &read("other")?)),
            RANGE => {
                let is_cargo = input.choice("dialect") == CARGO;
                let range = Range::read(input.text("range"), is_cargo)
                    .map_err(|problem| problem.in_field("range"))?;
                results::range(&range, input.text("versions"), control)
            }
            SORT => {
                let is_descending = input.choice("order") == DESCENDING;
                results::sort(input.text("versions"), is_descending, control)
            }
            _ => Ok(results::describe(&read("source")?)),
        }
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Text(text) = clip else {
            return None;
        };
        if text.len() > RECOGNIZED_LENGTH {
            return None;
        }
        let version = parse::read(text).ok()?;
        let ending = if version.pre.is_empty() {
            ""
        } else {
            ", a pre-release"
        };
        let input = Input::new(READ).with("source", text);
        let description = format!("Version {version}{ending}");
        Some(Recognition::new(Confidence::Possible, description, input))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        let input = Input::new(mode);
        Some(match mode {
            COMPARE => input.with("source", "1.4.2").with("other", "2.0.0-beta.1"),
            RANGE => input
                .with("range", "^1.2.0")
                .with("versions", "1.1.9\n1.2.0\n1.4.2\n1.5.0-rc.1\n2.0.0"),
            SORT => input.with("versions", "1.10.0\n1.9.0\n2.0.0-rc.1\n1.9.0-beta.2\n2.0.0"),
            _ => input.with("source", "1.2.3-rc.1+build.456"),
        })
    }
}
