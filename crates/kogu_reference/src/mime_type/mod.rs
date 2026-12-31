//! The tool that finds MIME types and file extensions.

mod catalog;
mod known;
mod parts;

use kogu_tool::{
    Clip, Column, Confidence, Control, Fact, Field, Group, Info, Input, Problem, Recognition,
    Report, Table, Tone, Tool,
};

use crate::{address::shorten, network::move_place};
use catalog::Entry;
use parts::MediaType;

static INFO: Info = Info {
    id: "mime-type",
    name: "MIME Type",
    summary: "Find MIME types and file extensions",
    group: Group::Network,
    keywords: &[
        "mime",
        "media type",
        "content-type",
        "file extension",
        "charset",
    ],
    icon: "file-type",
    contacts: None,
};

/// The shortest word that also finds types without an equal extension. A shorter word is
/// a part of most names.
const WORD_LENGTH: usize = 3;
/// The longest header that the start page reads, in bytes.
const RECOGNIZED_LENGTH: usize = 256;

/// Finds MIME types and file extensions.
#[derive(Debug)]
pub struct MimeType;

impl Tool for MimeType {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn fields(&self, _: &Input) -> Vec<Field> {
        vec![
            Field::line("source", "Extension, type, or words")
                .hint("png, image/*, or a Content-Type header")
                .optional(),
        ]
    }

    fn run(&self, input: &Input, _: &Control) -> Result<Report, Problem> {
        let source = input.text("source");
        let text = source.trim();
        if parts::is_candidate(text) {
            let start = source.len() - source.trim_start().len();
            let media_type = parts::parse(text)
                .map_err(|problem| move_place(problem, start).in_field("source"))?;
            return Ok(explain(&media_type));
        }
        let found = search(&text.to_lowercase());
        if found.is_empty() {
            let message = format!("No type and no extension contains \"{}\".", shorten(text));
            return Err(Problem::new(message)
                .hint("Type an extension such as png, or a word such as spreadsheet.")
                .in_field("source"));
        }
        Ok(Report::new().with(table(&found)))
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Text(text) = clip else {
            return None;
        };
        if text.len() > RECOGNIZED_LENGTH || text.contains('\n') || !text.contains('/') {
            return None;
        }
        let media_type = parts::parse(text).ok()?;
        let entry = catalog::find(&media_type.name);
        let is_typical = entry.is_some()
            || media_type.suffix().is_some()
            || !media_type.parameters.is_empty()
            || media_type.tree() != "Standards";
        if !media_type.has_known_top_level() || !is_typical {
            return None;
        }
        let description = match entry.map(|entry| entry.description) {
            None | Some("") => "MIME type".to_owned(),
            Some(description) => format!("MIME type, {description}"),
        };
        let input = Input::new("").with("source", text);
        Some(Recognition::new(Confidence::Likely, description, input))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        Some(Input::new(mode).with("source", "Content-Type: text/html; charset=utf-8"))
    }
}

type Found = Vec<(&'static str, &'static Entry)>;

/// Returns the types for a lowercase extension, a name of a file, or words.
fn search(text: &str) -> Found {
    if text.is_empty() {
        return catalog::entries().collect();
    }
    let (is_file, extension) = match text.rsplit_once('.') {
        Some((_, extension)) => (true, extension),
        None => (false, text),
    };
    let mut found = catalog::with_extension(extension);
    if !found.is_empty() && (is_file || text.chars().count() < WORD_LENGTH) {
        return found;
    }
    let words: Vec<_> = text.split_whitespace().collect();
    let has_all = |name: &str, entry: &Entry| {
        let description = entry.description.to_lowercase();
        words.iter().all(|word| {
            // The type `image/*` finds all images.
            let part = word.strip_suffix("/*").map(|first| format!("{first}/"));
            match part {
                Some(first) => name.starts_with(&first),
                None => {
                    let is_extension = |name: &&str| name.contains(word);
                    name.contains(word)
                        || description.contains(word)
                        || entry.extensions.iter().any(is_extension)
                }
            }
        })
    };
    let others = catalog::entries()
        .filter(|(name, entry)| has_all(name, entry) && !entry.extensions.contains(&extension));
    let others: Vec<_> = others.collect();
    found.extend(others);
    found
}

fn table(found: &Found) -> Table {
    let row = |(name, entry): &(&'static str, &'static Entry)| {
        vec![
            (*name).into(),
            entry.extension_list().into(),
            entry.description.into(),
            catalog::compressible(name).label().into(),
        ]
    };
    Table {
        title: "Types".to_owned(),
        columns: vec![
            Column::code("Type"),
            Column::code("Extensions"),
            Column::new("Description"),
            Column::new("Compressible"),
        ],
        rows: found.iter().map(row).collect(),
    }
}

/// Returns the name of the format for the last part of a type (RFC 6839).
fn structure(suffix: &str) -> String {
    match suffix {
        "gzip" | "zip" => suffix.to_owned(),
        "zstd" => "Zstandard".to_owned(),
        other => other.to_uppercase(),
    }
}

/// Explains a type with its parameters.
fn explain(media_type: &MediaType) -> Report {
    let name = media_type.name.as_str();
    let entry = catalog::find(name);
    let mut report = Report::new();
    let has_charset = media_type
        .parameters
        .iter()
        .any(|(name, _)| name == "charset");
    if name == "application/json" && has_charset {
        report = report.note(
            Tone::Caution,
            "The type application/json has no parameter charset. JSON is always UTF-8 (RFC 8259).",
        );
    }
    let mut facts = vec![Fact::new("Type", name)];
    match entry {
        Some(entry) if !entry.description.is_empty() => {
            facts.push(Fact::new("Description", entry.description));
        }
        Some(_) => {}
        None => {
            report = report.note(Tone::Plain, "The list of Kogu does not contain the type.");
        }
    }
    let registration = match (media_type.tree(), catalog::is_registered(name)) {
        ("Standards", Some(false)) => "Not registered",
        ("Standards", None) => "Unknown",
        (tree, _) => tree,
    };
    let note = match registration {
        "Vendor" => "a company or a project defines the type",
        "Personal" => "a person defines the type",
        "Unknown" => "the tool does not know whether the registry of the IANA contains the type",
        "Not registered" => "the registry of the IANA does not contain the type",
        _ => "the form of the types that a standard defines",
    };
    facts.push(Fact::new("Registration", registration).note(note));
    if let Some(suffix) = media_type.suffix() {
        let fact = Fact::new("Structure", structure(suffix));
        facts.push(fact.note("a general program can read the content"));
    }
    if let Some(entry) = entry.filter(|entry| !entry.extensions.is_empty()) {
        facts.push(Fact::new("Extensions", entry.extension_list()));
    }
    let compressible = catalog::compressible(name).label();
    facts.push(Fact::new("Compressible", compressible));
    report = report.facts("Type", facts);
    if media_type.parameters.is_empty() {
        return report;
    }
    let parameters = media_type.parameters.iter();
    let parameters = parameters.map(|(name, value)| Fact::new(name.as_str(), value.as_str()));
    report.facts("Parameters", parameters.collect())
}

#[cfg(test)]
mod tests;
