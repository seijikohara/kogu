//! The tool for structured data.

use kogu_tool::{
    Choice, Clip, Control, Field, Group, Info, Input, Language, Problem, Recognition, Report, Tool,
};

use crate::{
    document::load,
    examples,
    format::{FORMATS, Format},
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

const MODES: &[Choice] = &[Choice::new(FORMAT_MODE, "Format")];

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
        vec![
            source,
            format,
            Field::choice("style", "Style", STYLES),
            Field::switch("sorts_keys", "Sort the keys", false),
        ]
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        let format = Format::from_choice(input.choice(FORMAT));
        with_large_stack(|| {
            let source = load(input, SOURCE, format)?;
            let style = Style::from_choice(input.choice("style"));
            modes::format::run(&source, style, input.is_on("sorts_keys"), control)
                .map_err(|problem| in_source(problem))
        })
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        recognize::recognize(clip)
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        examples::example(mode)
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
