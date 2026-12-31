//! Finds the values that match a query.

use kogu_tool::{
    Cell, Choice, Column, Control, Language, Note, Problem, Report, Table, Text, format as texts,
};

use super::{add_text, with_notes};
use crate::{
    document::{Source, caution, plain, read},
    format::Format,
    json,
    output::{Output, Style},
    query::{jq, jsonpath, xpath},
    value::Lines,
    xml,
};

/// The languages for all formats except XML, which has only XPath.
pub const LANGUAGES: &[Choice] = &[Choice::new("jsonpath", "JSONPath"), Choice::new(JQ, "jq")];

/// The choice for jq.
pub const JQ: &str = "jq";

/// The highest number of rows with a place.
const MAX_ROWS: usize = 100_000;

/// The highest number of characters of a value in a row.
const MAX_CELL: usize = 200;

/// Runs a query. XML always uses XPath.
///
/// # Errors
///
/// Returns a problem in the content or in the query.
pub fn run(
    source: &Source,
    query: &str,
    language: &str,
    control: &Control,
) -> Result<Report, Problem> {
    if source.format == Format::Xml {
        return xpath(&source.text, query, control);
    }
    let values = read(source, control)?;
    let mut notes = values.notes(&source.text, false);
    let root = values.into_root();
    let report = if language == JQ {
        let results = jq::run(&root, query, control)?;
        if results.has_more {
            let count = texts::count(results.nodes.len(), "result");
            notes.push(caution(format!("The text has only the first {count}.")));
        }
        let mut output = Output::default();
        for (index, node) in results.nodes.iter().enumerate() {
            control.check()?;
            if index > 0 {
                output.push("\n");
            }
            json::write_to(&mut output, node, Style::TWO);
        }
        let count = results.nodes.len();
        result(count, "result", output, Format::Json.language())
    } else {
        let matches = jsonpath::select(&root, query, control)?;
        let nodes: Vec<_> = matches.iter().map(|found| found.node).collect();
        let output = match nodes.as_slice() {
            [node] => json::write(node, Style::TWO),
            nodes => json::write_list(nodes, Style::TWO),
        };
        let lines = Lines::new(&source.text);
        let rows = matches.iter().take(MAX_ROWS).map(|found| Row {
            location: found.location.clone(),
            line: lines.at(found.node.span.start),
            value: json::preview(found.node),
        });
        let report = result(nodes.len(), "match", output, Format::Json.language());
        with_places(report, rows.collect(), nodes.len(), &mut notes)
    };
    Ok(with_notes(notes, report))
}

fn xpath(source: &str, query: &str, control: &Control) -> Result<Report, Problem> {
    let tree = xml::read(source, control)?;
    let nodes = match xpath::select(&tree, query, control)? {
        xpath::Answer::Value(value) => {
            let text = Text::new("Result", value, Language::Plain, "result");
            return Ok(Report::new().with(text));
        }
        xpath::Answer::Nodes(nodes) => nodes,
    };
    let lines = Lines::new(source);
    let mut output = Output::default();
    let mut rows = Vec::new();
    let mut has_only_elements = true;
    for (index, found) in nodes.iter().enumerate() {
        control.check()?;
        if output.is_full && rows.len() == MAX_ROWS {
            break;
        }
        if index > 0 {
            output.push("\n");
        }
        output.push(&found.text);
        has_only_elements &= found.is_element;
        if rows.len() < MAX_ROWS {
            rows.push(Row {
                location: found.location,
                line: lines.at(found.start),
                value: shorten(&found.text),
            });
        }
    }
    let language = if has_only_elements {
        Language::Xml
    } else {
        Language::Plain
    };
    let mut notes = Vec::new();
    let report = result(nodes.len(), "match", output, language);
    let report = with_places(report, rows, nodes.len(), &mut notes);
    Ok(with_notes(notes, report))
}

/// Creates a report with the matching values in one text.
fn result(count: usize, noun: &str, output: Output, language: Language) -> Report {
    if count == 0 {
        return Report::new().with(plain("No value matches the query."));
    }
    let title = match (count, noun) {
        (1, noun) => format!("1 {noun}"),
        (count, "match") => format!("{} matches", texts::number(count as u64)),
        (count, noun) => texts::count(count, noun),
    };
    let mut report = Report::new();
    add_text(&mut report, &title, output, language, "matches");
    report
}

/// The place of a matching value.
struct Row {
    location: String,
    line: usize,
    value: String,
}

/// Adds the places of the matching values.
fn with_places(report: Report, rows: Vec<Row>, count: usize, notes: &mut Vec<Note>) -> Report {
    if rows.is_empty() {
        return report;
    }
    if rows.len() < count {
        let rows = texts::number(rows.len() as u64);
        notes.push(caution(format!(
            "The table has only the first {rows} places."
        )));
    }
    let rows = rows.into_iter().map(|row| {
        vec![
            Cell::from(row.location),
            Cell::from(row.line.to_string()),
            Cell::from(row.value),
        ]
    });
    report.with(Table {
        title: "Places".to_owned(),
        columns: vec![
            Column::code("Location"),
            Column::number("Line"),
            Column::code("Value"),
        ],
        rows: rows.collect(),
    })
}

/// Returns the start of a text in one line.
fn shorten(text: &str) -> String {
    let mut words = String::new();
    for character in text.chars().take(MAX_CELL) {
        words.push(if character.is_control() {
            ' '
        } else {
            character
        });
    }
    if text.chars().nth(MAX_CELL).is_some() {
        words.push('\u{2026}');
    }
    words
}
