//! Creates a JSON Schema, and checks a text against a JSON Schema.

use kogu_tool::{Cell, Column, Control, Note, Problem, Report, Table, Tone, format as texts};

use super::{add_text, with_notes};
use crate::{
    document::{NO_TYPES, Source, Values, plain, read},
    format::Format,
    json,
    output::Style,
    schema,
    shape::Shape,
    value::Lines,
};

/// Creates a schema that the text matches. Each document of YAML is an example.
///
/// # Errors
///
/// Returns a problem with the place of the first error.
pub fn create(source: &Source, control: &Control) -> Result<Report, Problem> {
    let values = read(source, control)?;
    let notes = notes(source, &values, true);
    let shape = Shape::of(&values.nodes, source.format == Format::Xml, control)?;
    let output = json::write(&schema::create(&shape), Style::TWO);
    let mut report = Report::new();
    let language = Format::Json.language();
    add_text(&mut report, "JSON Schema", output, language, "schema");
    Ok(with_notes(notes, report))
}

/// Checks a text against a schema.
///
/// # Errors
///
/// Returns a problem with the place of the first error in the text, or a problem in the
/// field of the schema.
pub fn check(
    source: &Source,
    schema: &Source,
    field: &'static str,
    control: &Control,
) -> Result<Report, Problem> {
    let in_field = |problem: Problem| {
        if problem.is_canceled() {
            problem
        } else {
            problem.in_field(field)
        }
    };
    let values = read(source, control)?;
    if matches!(schema.format, Format::Xml | Format::Toml) {
        let name = schema.format.name();
        let message = format!("The schema is {name}. A JSON Schema is JSON or YAML.");
        return Err(in_field(Problem::new(message).hint("Paste a JSON Schema.")));
    }
    let schema = read(schema, control).map_err(in_field)?.into_root();
    let mut notes = notes(source, &values, false);
    let root = values.into_root();
    let result = schema::check(&root, &schema, control).map_err(in_field)?;
    if result.items.is_empty() {
        let report = Report::new().note(Tone::Good, "The content matches the schema.");
        return Ok(with_notes(notes, report));
    }
    let count = texts::count(result.items.len(), "violation");
    let conclusion = if result.has_more {
        notes.push(plain(format!("The table has only the first {count}.")));
        format!("The content has more than {count} of the schema.")
    } else {
        format!("The content has {count} of the schema.")
    };
    let lines = Lines::new(&source.text);
    let rows = result.items.into_iter().map(|violation| {
        vec![
            Cell::from(violation.location),
            Cell::from(lines.at(violation.start).to_string()),
            Cell::from(violation.value),
            Cell::from(violation.reason),
        ]
    });
    let table = Table {
        title: "Violations".to_owned(),
        columns: vec![
            Column::code("Location"),
            Column::number("Line"),
            Column::code("Value"),
            Column::new("Reason"),
        ],
        rows: rows.collect(),
    };
    let mut report = with_notes(notes, Report::new().with(table));
    let conclusion = Note {
        tone: Tone::Bad,
        text: conclusion,
    };
    report.parts.insert(0, conclusion.into());
    Ok(report)
}

fn notes(source: &Source, values: &Values, keeps_documents: bool) -> Vec<Note> {
    let mut notes = values.notes(&source.text, keeps_documents);
    if source.format == Format::Xml {
        notes.push(plain(NO_TYPES));
    }
    notes
}
