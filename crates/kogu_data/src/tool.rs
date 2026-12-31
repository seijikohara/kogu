//! The tool for structured data.

use kogu_tool::{
    Choice, Clip, Control, Field, Group, Info, Input, Language, Problem, Recognition, Report, Tool,
};

use crate::{
    document::{Source, load},
    examples,
    format::{FORMATS, Format, TARGETS},
    modes,
    output::{STYLES, Style},
    recognize,
    stack::with_large_stack,
};

/// The field with the content.
pub const SOURCE: &str = "source";
/// The field with the format of the content.
const FORMAT: &str = "format";

/// The mode that formats a text.
pub const FORMAT_MODE: &str = "format";

static INFO: Info = Info {
    id: "structured-data",
    name: "Structured Data",
    summary: "Format, query, compare, and convert JSON, YAML, XML, and TOML",
    group: Group::Data,
    keywords: &[
        "json", "yaml", "yml", "xml", "toml", "format", "pretty", "minify", "validate", "jsonpath",
        "jq", "xpath", "schema", "types",
    ],
    icon: "braces",
    contacts: None,
};

/// The mode that converts a text to another format.
pub const CONVERT_MODE: &str = "convert";

const MODES: &[Choice] = &[
    Choice::new(FORMAT_MODE, "Format"),
    Choice::new(CONVERT_MODE, "Convert"),
];

/// Formats, queries, compares, and converts structured data.
#[derive(Debug)]
pub struct StructuredData;

impl Tool for StructuredData {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn modes(&self) -> &'static [Choice] {
        MODES
    }

    fn fields(&self, input: &Input) -> Vec<Field> {
        let format = Format::from_choice(input.choice(FORMAT));
        let language = format.map_or(Language::Plain, Format::language);
        let source = Field::content(SOURCE, "Content", language)
            .hint("Paste JSON, YAML, XML, or TOML, or drop a file");
        let format = Field::choice(FORMAT, "Format", FORMATS);
        match input.mode() {
            CONVERT_MODE => vec![
                source,
                format,
                Field::choice("to", "Convert to", TARGETS).preselect("yaml"),
            ],
            _ => vec![
                source,
                format,
                Field::choice("style", "Style", STYLES),
                Field::switch("sorts_keys", "Sort the keys", false),
            ],
        }
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        with_large_stack(|| {
            let format = Format::from_choice(input.choice(FORMAT));
            let source = load(input, SOURCE, format)?;
            run_mode(input, &source, control)
        })
        .map_err(in_source)
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        recognize::recognize(clip)
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        examples::example(mode)
    }
}

fn run_mode(input: &Input, source: &Source, control: &Control) -> Result<Report, Problem> {
    match input.mode() {
        CONVERT_MODE => {
            let to = Format::from_choice(input.choice("to")).unwrap_or(Format::Json);
            modes::convert::run(source, to, control)
        }
        _ => {
            let style = Style::from_choice(input.choice("style"));
            modes::format::run(source, style, input.is_on("sorts_keys"), control)
        }
    }
}

/// Assigns a problem to the content if it has no other field.
fn in_source(problem: Problem) -> Problem {
    if problem.field.is_some() || problem.is_canceled() {
        problem
    } else {
        problem.in_field(SOURCE)
    }
}
