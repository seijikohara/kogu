//! Converts a text to another format.

use kogu_tool::{Control, Note, Problem, Report, format as texts};

use super::{add_text, subject, with_notes};
use crate::{
    document::{NO_TYPES, Source, Values, caution, plain, read},
    format::Format,
    json,
    output::{Output, Style},
    toml,
    value::{Kind, Node},
    xml, yaml,
};

/// Converts a text to a format.
///
/// # Errors
///
/// Returns a problem with the place of the first error, or a problem if the format cannot
/// contain the value.
pub fn run(source: &Source, to: Format, control: &Control) -> Result<Report, Problem> {
    let values = read(source, control)?;
    let mut notes = values.notes(&source.text, to == Format::Yaml);
    source_notes(source.format, &values, to, &mut notes);
    let output = match to {
        Format::Yaml => yaml::write(&yaml::from_nodes(&values.nodes), Style::TWO, ""),
        Format::Json => json::write(&values.into_root(), Style::TWO),
        Format::Xml => to_xml(&values.into_root(), &mut notes),
        Format::Toml => to_toml(values.into_root(), &mut notes)?,
    };
    let mut report = Report::new();
    add_text(&mut report, to.name(), output, to.language(), "converted");
    Ok(with_notes(notes, report))
}

/// Tells what the values lost at the time of the reading.
fn source_notes(from: Format, values: &Values, to: Format, notes: &mut Vec<Note>) {
    if values.has_comments {
        notes.push(caution("The result does not contain the comments."));
    }
    let traits = &values.traits;
    if traits.aliases > 0 {
        let subject = if traits.aliases == 1 {
            "1 alias became a copy".to_owned()
        } else {
            let count = texts::number(traits.aliases as u64);
            format!("{count} aliases became copies")
        };
        notes.push(plain(format!("{subject} of the value.")));
    }
    if traits.tags > 0 {
        let subject = subject(traits.tags, "tag", "is", "are");
        notes.push(caution(format!("{subject} not in the result.")));
    }
    if traits.octals.count > 0 {
        let subject = subject(traits.octals.count, "number", "starts", "start");
        let first = &traits.octals.first;
        notes.push(caution(format!(
            "{subject} with a zero, such as {first}. A reader of YAML 1.1 reads such a number \
             as octal. The result has it as decimal."
        )));
    }
    let lost = &values.lost;
    if lost.instructions > 0 {
        let subject = subject(lost.instructions, "processing instruction", "is", "are");
        notes.push(caution(format!("{subject} not in the result.")));
    }
    if lost.mixed > 0 {
        let subject = subject(lost.mixed, "element", "has", "have");
        notes.push(caution(format!(
            "{subject} a text between other elements. The key #text contains it without its place."
        )));
    }
    if lost.unordered > 0 {
        let subject = subject(lost.unordered, "element", "has", "have");
        notes.push(caution(format!(
            "{subject} elements with different names in a mixed order. The result groups the \
             elements by their names."
        )));
    }
    let has_attributes = |node: &Node| any(node, &|key, _| key.starts_with('@'));
    if from == Format::Xml && to != Format::Xml {
        if values.nodes.iter().any(has_attributes) {
            notes.push(plain("The keys of the attributes start with @."));
        }
        notes.push(plain(NO_TYPES));
    }
    let count = |is_counted: &dyn Fn(&Kind) -> bool| -> usize {
        values
            .nodes
            .iter()
            .map(|node| count_values(node, is_counted))
            .sum()
    };
    if matches!(to, Format::Json | Format::Xml) {
        let dates = count(&|kind| matches!(kind, Kind::Date(_)));
        if dates > 0 && to == Format::Json {
            let subject = subject(dates, "date", "became a text", "became texts");
            notes.push(caution(format!(
                "{subject}, because JSON has no type for it."
            )));
        }
        let numbers = count(&|kind| matches!(kind, Kind::NotFinite(_)));
        if numbers > 0 && to == Format::Json {
            let subject = subject(numbers, "number", "became a text", "became texts");
            notes.push(caution(format!(
                "{subject}, because JSON has no infinity and no NaN."
            )));
        }
    }
}

/// Returns whether a key or its value has a property.
fn any(node: &Node, test: &impl Fn(&str, &Node) -> bool) -> bool {
    match &node.kind {
        Kind::List(items) => items.iter().any(|item| any(item, test)),
        Kind::Map(members) => members
            .iter()
            .any(|member| test(&member.key, &member.value) || any(&member.value, test)),
        _ => false,
    }
}

fn count_values(node: &Node, is_counted: &dyn Fn(&Kind) -> bool) -> usize {
    match &node.kind {
        Kind::List(items) => items
            .iter()
            .map(|item| count_values(item, is_counted))
            .sum(),
        Kind::Map(members) => members
            .iter()
            .map(|member| count_values(&member.value, is_counted))
            .sum(),
        kind => usize::from(is_counted(kind)),
    }
}

fn to_xml(root: &Node, notes: &mut Vec<Note>) -> Output {
    let (output, changed) = xml::write(root, Style::TWO);
    if changed.nulls > 0 {
        let subject = subject(changed.nulls, "null value", "became", "became");
        notes.push(caution(format!("{subject} an empty element.")));
    }
    if changed.names > 0 {
        let subject = subject(changed.names, "key", "has", "have");
        notes.push(caution(format!(
            "{subject} another name, because XML does not permit all characters in a name."
        )));
    }
    if changed.empty_lists > 0 {
        let subject = subject(changed.empty_lists, "empty list", "has", "have");
        notes.push(caution(format!("{subject} no element in the result.")));
    }
    if changed.characters > 0 {
        let subject = subject(changed.characters, "control character", "became", "became");
        notes.push(caution(format!("{subject} the sign \u{fffd}.")));
    }
    output
}

fn to_toml(mut root: Node, notes: &mut Vec<Note>) -> Result<Output, Problem> {
    let mut adapted = toml::Adapted::default();
    toml::adapt(&mut root, &mut adapted);
    let Kind::Map(members) = &root.kind else {
        let name = match &root.kind {
            Kind::List(_) => "a list",
            _ => "a single value",
        };
        let message = format!("TOML needs keys at the top, and the content is {name}.");
        return Err(Problem::new(message).hint("Put the content into an object with one key."));
    };
    if adapted.nulls > 0 {
        let subject = subject(adapted.nulls, "null value", "is", "are");
        notes.push(caution(format!(
            "{subject} not in the result, because TOML has no null."
        )));
    }
    if adapted.long_numbers > 0 {
        let subject = subject(
            adapted.long_numbers,
            "whole number",
            "became a text",
            "became texts",
        );
        notes.push(caution(format!(
            "{subject}, because a whole number of TOML has 64 bits."
        )));
    }
    Ok(toml::write(members, Style::TWO))
}
