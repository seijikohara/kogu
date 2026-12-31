//! The tool for structured data.

use kogu_tool::{
    Choice, Clip, Content, Control, Field, Group, Info, Input, Language, Problem, Recognition,
    Report, Tool, format as texts,
};

use crate::{
    document::{Source, load},
    examples,
    format::{FORMATS, Format, TARGETS},
    modes::{
        self,
        query::{JQ, LANGUAGES},
    },
    output::{STYLES, Style},
    query::{MAX_QUERY, QUERY, problem},
    recognize,
    stack::with_large_stack,
    types::LANGUAGES as PROGRAMS,
};

/// The field with the content.
pub const SOURCE: &str = "source";
/// The field with the second content.
pub const OTHER: &str = "other";
/// The field with the schema.
pub const SCHEMA: &str = "schema";
/// The field with the task of the mode for schemas.
pub const TASK: &str = "task";
/// The task that checks a text against a schema.
pub const CHECK: &str = "check";

const TASKS: &[Choice] = &[
    Choice::new("create", "Create a schema"),
    Choice::new(CHECK, "Check against a schema"),
];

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

/// The mode that finds values.
pub const QUERY_MODE: &str = "query";
/// The mode that compares two texts.
pub const COMPARE_MODE: &str = "compare";
/// The mode that converts a text to another format.
pub const CONVERT_MODE: &str = "convert";
/// The mode that creates a schema and checks a text against a schema.
pub const SCHEMA_MODE: &str = "schema";
/// The mode that creates types for a program.
pub const TYPES_MODE: &str = "types";

/// The field with the language of the query. The mode for types has another field for the
/// language of the program.
pub const QUERY_LANGUAGE: &str = "query_language";

/// The field with the language of the program.
const PROGRAM: &str = "language";
/// The field with the name of the first type.
const NAME: &str = "name";
/// The name of the first type if the field is empty.
const DEFAULT_NAME: &str = "Root";

const MODES: &[Choice] = &[
    Choice::new(FORMAT_MODE, "Format"),
    Choice::new(QUERY_MODE, "Query"),
    Choice::new(COMPARE_MODE, "Compare"),
    Choice::new(CONVERT_MODE, "Convert"),
    Choice::new(SCHEMA_MODE, "Schema"),
    Choice::new(TYPES_MODE, "Types"),
];

/// Formats, queries, compares, and converts structured data, and describes its types.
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
            QUERY_MODE => query_fields(input, source, format),
            COMPARE_MODE => vec![
                Field {
                    label: "Left",
                    ..source
                },
                format,
                Field::content(OTHER, "Right", Language::Plain)
                    .hint("Paste the other content. It can have another format")
                    .help("The tool finds the format of the right content."),
            ],
            CONVERT_MODE => vec![
                source,
                format,
                Field::choice("to", "Convert to", TARGETS).preselect("yaml"),
            ],
            SCHEMA_MODE => {
                let mut fields = vec![source, format, Field::choice(TASK, "Task", TASKS)];
                if input.choice(TASK) == CHECK {
                    let schema = Field::content(SCHEMA, "Schema", Language::Json)
                        .hint("Paste a JSON Schema as JSON or YAML, or drop a file")
                        .help("Kogu does not load a schema from another file or address.");
                    fields.push(schema);
                }
                fields
            }
            TYPES_MODE => vec![
                source,
                format,
                Field::choice(PROGRAM, "Language", PROGRAMS),
                Field::line(NAME, "Name").hint(DEFAULT_NAME).optional(),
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

/// Returns the fields for a query. XML has only one language, so it needs no choice.
fn query_fields(input: &Input, source: Field, format: Field) -> Vec<Field> {
    let query = Field::line(QUERY, "Query");
    if is_xml(input) {
        let query = query.hint("//item[1]/name").help(
            "XPath 1.0. Write a name as in the content. A name without a prefix also finds \
             elements in a default namespace.",
        );
        return vec![source, format, query];
    }
    let language = Field::choice(QUERY_LANGUAGE, "Language", LANGUAGES);
    let query = if input.choice(QUERY_LANGUAGE) == JQ {
        query.hint(".items[] | select(.price > 10) | .name")
    } else {
        query.hint("$.items[?@.price > 10].name")
    };
    vec![source, format, language, query]
}

/// Returns whether the content is probably XML. The form must not read a file.
fn is_xml(input: &Input) -> bool {
    let format = Format::from_choice(input.choice(FORMAT));
    let format = format.or_else(|| match input.content(SOURCE) {
        Content::File(path) => Format::from_path(path),
        Content::Text(text) => {
            let text = text.trim_start_matches('\u{feff}').trim_start();
            text.starts_with('<').then_some(Format::Xml)
        }
    });
    format == Some(Format::Xml)
}

fn run_mode(input: &Input, source: &Source, control: &Control) -> Result<Report, Problem> {
    match input.mode() {
        QUERY_MODE => {
            let language = input.choice(QUERY_LANGUAGE);
            let query = input.text(QUERY);
            if query.len() > MAX_QUERY {
                let limit = texts::bytes(MAX_QUERY as u64);
                return Err(problem(format!("The query is longer than {limit}."))
                    .hint("Use a shorter query."));
            }
            modes::query::run(source, query, language, control)
        }
        COMPARE_MODE => {
            // The format of the form is for the left content. It helps only if the right one
            // has no sign of a format.
            let format = Format::from_choice(input.choice(FORMAT));
            let other = load(input, OTHER, None).or_else(|problem| match format {
                Some(_) => load(input, OTHER, format),
                None => Err(problem),
            })?;
            modes::compare::run(source, &other, OTHER, control)
        }
        CONVERT_MODE => {
            let to = Format::from_choice(input.choice("to")).unwrap_or(Format::Json);
            modes::convert::run(source, to, control)
        }
        SCHEMA_MODE if input.choice(TASK) == CHECK => {
            let schema = load(input, SCHEMA, None)?;
            modes::schema::check(source, &schema, SCHEMA, control)
        }
        SCHEMA_MODE => modes::schema::create(source, control),
        TYPES_MODE => {
            let name = match input.text(NAME).trim() {
                "" => DEFAULT_NAME,
                name => name,
            };
            modes::types::run(source, input.choice(PROGRAM), name, control)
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
