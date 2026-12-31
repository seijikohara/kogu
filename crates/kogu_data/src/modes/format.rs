//! Formats a text.

use kogu_tool::{Control, Fact, Note, Problem, Report, format as texts};

use super::{add_text, with_notes};
use crate::{
    document::{Source, caution, duplicates_text, plain},
    format::Format,
    json,
    output::{Output, Style},
    toml,
    value::{Size, measure, sort_keys},
    xml, yaml,
};

/// A formatted text and its description.
struct Formatted {
    output: Output,
    facts: Vec<Fact>,
    notes: Vec<Note>,
}

/// Formats a text in its own format.
///
/// # Errors
///
/// Returns a problem with the place of the first error.
pub fn run(
    source: &Source,
    style: Style,
    sorts_keys: bool,
    control: &Control,
) -> Result<Report, Problem> {
    let text = source.text.as_ref();
    let mut formatted = match source.format {
        Format::Json => json(text, style, sorts_keys, control)?,
        Format::Yaml => yaml(text, style, sorts_keys, control)?,
        Format::Xml => xml(text, style, sorts_keys, control)?,
        Format::Toml => toml(text, style, sorts_keys, control)?,
    };
    let has_line = formatted.output.text.ends_with('\n');
    if !has_line && text.ends_with('\n') && style != Style::Compact {
        formatted.output.push("\n");
    }
    let bytes = |text: &str| texts::bytes(text.len() as u64);
    let mut facts = vec![Fact::new("Format", source.format.name())];
    facts.append(&mut formatted.facts);
    let before = format!("{} before", bytes(text));
    facts.push(Fact::new("Size", bytes(&formatted.output.text)).note(before));
    let mut report = Report::new();
    add_text(
        &mut report,
        "Formatted",
        formatted.output,
        source.format.language(),
        "formatted",
    );
    Ok(with_notes(formatted.notes, report.facts("Content", facts)))
}

fn size_facts(size: Size) -> Vec<Fact> {
    let number = |number: usize| texts::number(number as u64);
    vec![
        Fact::new("Keys", number(size.keys)),
        Fact::new("Values", number(size.values)),
        Fact::new("Depth", number(size.depth)),
    ]
}

fn json(
    source: &str,
    style: Style,
    sorts_keys: bool,
    control: &Control,
) -> Result<Formatted, Problem> {
    let mut json = json::read(source, control)?;
    let facts = size_facts(measure(&json.root, control)?);
    if sorts_keys {
        sort_keys(&mut json.root);
    }
    let mut notes = Vec::new();
    if let Some(text) = duplicates_text(&json.duplicates, source) {
        notes.push(caution(text + " The result keeps all of them."));
    }
    let removed: Vec<_> = [
        (json.comments, "comment"),
        (json.trailing_commas, "trailing comma"),
    ]
    .into_iter()
    .filter(|(count, _)| *count > 0)
    .map(|(count, noun)| texts::count(count, noun))
    .collect();
    if !removed.is_empty() {
        notes.push(plain(format!(
            "The result is strict JSON without {} of the source.",
            removed.join(" and ")
        )));
    }
    Ok(Formatted {
        output: json::write_source(&json.root, style, source),
        facts,
        notes,
    })
}

fn yaml(
    source: &str,
    style: Style,
    sorts_keys: bool,
    control: &Control,
) -> Result<Formatted, Problem> {
    let mut stream = yaml::read(source, control)?;
    let (size, duplicates) = yaml::inspect(&stream);
    let mut facts = size_facts(size);
    if stream.documents.len() > 1 {
        let count = texts::number(stream.documents.len() as u64);
        facts.insert(0, Fact::new("Documents", count));
    }
    let mut notes = Vec::new();
    if let Some(text) = duplicates_text(&duplicates, source) {
        notes.push(caution(text + " The result keeps all of them."));
    }
    if sorts_keys && !yaml::sort(&mut stream) {
        notes.push(caution(
            "A document with an alias keeps its order, because an alias must be after its anchor.",
        ));
    }
    if style == Style::Tab {
        notes.push(plain("YAML does not permit tabs. The result has 2 spaces."));
    }
    if style == Style::Compact && stream.comments > 0 {
        notes.push(caution("The compact style has no comments."));
    }
    Ok(Formatted {
        output: yaml::write(&stream, style, source),
        facts,
        notes,
    })
}

fn xml(
    source: &str,
    style: Style,
    sorts_keys: bool,
    control: &Control,
) -> Result<Formatted, Problem> {
    let tree = xml::read(source, control)?;
    let mut elements = 0;
    let mut attributes = 0;
    let mut depth = 0;
    let mut levels = vec![0_usize; tree.nodes.len()];
    for (id, node) in tree.nodes.iter().enumerate() {
        if let Some(element) = tree.element(id) {
            elements += 1;
            attributes += element.attributes.len();
            levels[id] = levels[node.parent] + 1;
            depth = depth.max(levels[id]);
        }
    }
    let number = |number: usize| texts::number(number as u64);
    let facts = vec![
        Fact::new("Elements", number(elements)),
        Fact::new("Attributes", number(attributes)),
        Fact::new("Depth", number(depth)),
    ];
    let formatted = xml::format(&tree, style, sorts_keys);
    let mut notes = Vec::new();
    if formatted.kept_spaces > 0 {
        notes.push(plain(format!(
            "{} with spaces between two tags in a line did not change, because the spaces can be \
             a part of a text.",
            texts::count(formatted.kept_spaces, "element")
        )));
    }
    Ok(Formatted {
        output: formatted.output,
        facts,
        notes,
    })
}

fn toml(
    source: &str,
    style: Style,
    sorts_keys: bool,
    control: &Control,
) -> Result<Formatted, Problem> {
    let root = toml::read(source, control)?;
    let mut notes = Vec::new();
    if style == Style::Compact && toml::has_comments(source) {
        notes.push(caution("The compact style has no comments."));
    }
    Ok(Formatted {
        output: toml::format(source, style, sorts_keys)?,
        facts: size_facts(measure(&root, control)?),
        notes,
    })
}
