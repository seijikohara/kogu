//! Reads the content of a field in each format.

use std::borrow::Cow;

use kogu_tool::{Content, Control, Input, Note, Problem, Tone, format as texts};

use crate::{
    format::{Format, detect},
    json,
    value::{Duplicate, Kind, Node, keep_last_values, line_at},
    xml, yaml,
};

/// The highest number of bytes in a source.
pub const MAX_SOURCE: usize = 20_000_000;

/// A text with its format.
#[derive(Debug)]
pub struct Source<'a> {
    /// The text.
    pub text: Cow<'a, str>,
    /// The format.
    pub format: Format,
}

/// Reads the text of a field. The choice `None` means that the tool finds the format.
///
/// # Errors
///
/// Returns a problem if the file is not readable, if the text is too long, or if the format
/// is not known.
pub fn load<'a>(
    input: &'a Input,
    field: &'static str,
    format: Option<Format>,
) -> Result<Source<'a>, Problem> {
    let content = input.content(field);
    let text = content
        .text(MAX_SOURCE as u64)
        .map_err(|problem| problem.in_field(field))?;
    if text.len() > MAX_SOURCE {
        let limit = texts::bytes(MAX_SOURCE as u64);
        return Err(Problem::new(format!("The content is larger than {limit}."))
            .hint("Use a part of the content.")
            .in_field(field));
    }
    let from_name = match content {
        Content::File(path) => Format::from_path(path),
        Content::Text(_) => None,
    };
    let format = format.or(from_name).or_else(|| detect(&text));
    let Some(format) = format else {
        return Err(
            Problem::new("The content has no sign of JSON, YAML, XML, or TOML.")
                .hint("Select the format, or check the content.")
                .in_field(field),
        );
    };
    Ok(Source { text, format })
}

/// The values of a text, and what they do not contain.
#[derive(Debug)]
pub struct Values {
    /// One value for each document. Only YAML can have several.
    pub nodes: Vec<Node>,
    /// The keys that occur again in the same map. The values have only the last one.
    pub duplicates: Vec<Duplicate>,
    /// Whether the text has comments.
    pub has_comments: bool,
    /// The number of `\u` escapes without the other half of a surrogate pair.
    pub lone_surrogates: usize,
    /// What the values of YAML lost.
    pub traits: yaml::Traits,
    /// What the values of XML lost.
    pub lost: xml::Lost,
}

/// Reads the values of a text.
///
/// # Errors
///
/// Returns a problem with the place of the first error.
pub fn read(source: &Source, control: &Control) -> Result<Values, Problem> {
    let mut values = Values {
        nodes: Vec::new(),
        duplicates: Vec::new(),
        has_comments: false,
        lone_surrogates: 0,
        traits: yaml::Traits::default(),
        lost: xml::Lost::default(),
    };
    let text = source.text.as_ref();
    match source.format {
        Format::Json => {
            let mut json = json::read(text, control)?;
            if !json.duplicates.is_empty() {
                keep_last_values(&mut json.root);
            }
            values.nodes.push(json.root);
            values.duplicates = json.duplicates;
            values.has_comments = json.comments > 0;
            values.lone_surrogates = json.lone_surrogates;
        }
        Format::Yaml => {
            let stream = yaml::read(text, control)?;
            (values.nodes, values.traits) = yaml::resolve_all(&stream, control)?;
            values.duplicates = std::mem::take(&mut values.traits.duplicates);
            values.has_comments = stream.comments > 0;
        }
        Format::Xml => {
            let (node, lost) = xml::to_node(&xml::read(text, control)?);
            values.nodes.push(node);
            values.has_comments = lost.comments > 0;
            values.lost = lost;
        }
        Format::Toml => {
            values.nodes.push(crate::toml::read(text, control)?);
            values.has_comments = crate::toml::has_comments(text);
        }
    }
    if values.nodes.is_empty() {
        return Err(Problem::new("The content has no value.").hint("Add a key and a value."));
    }
    Ok(values)
}

impl Values {
    /// Returns one value for all documents. Several documents become a list.
    pub fn into_root(mut self) -> Node {
        if self.nodes.len() == 1 {
            return self.nodes.remove(0);
        }
        let end = self.nodes.last().map_or(0, |node| node.span.end);
        Node {
            kind: Kind::List(self.nodes),
            span: 0..end,
        }
    }

    /// Returns the sentences about the values that differ from the source. Several documents
    /// become a list if the result cannot keep them.
    pub fn notes(&self, source: &str, keeps_documents: bool) -> Vec<Note> {
        let mut notes = Vec::new();
        if let Some(text) = duplicates_text(&self.duplicates, source) {
            notes.push(caution(text + " The result uses the last value."));
        }
        if self.lone_surrogates > 0 {
            notes.push(caution(format!(
                "{} \\u without the other half became the sign \u{fffd}.",
                texts::count(self.lone_surrogates, "escape")
            )));
        }
        if self.nodes.len() > 1 && !keeps_documents {
            let count = texts::count(self.nodes.len(), "document");
            notes.push(plain(format!("The {count} are the entries of a list.")));
        }
        notes
    }
}

/// The sentence about the values of XML.
pub const NO_TYPES: &str = "XML has no types, so all values are texts.";

/// Returns a sentence about the keys that occur again.
pub fn duplicates_text(duplicates: &[Duplicate], source: &str) -> Option<String> {
    let first = duplicates.first()?;
    let line = line_at(source, first.span.start);
    let key = &first.key;
    Some(match duplicates.len() {
        1 => format!("The key {key} occurs again in the same object on line {line}."),
        count => format!(
            "{} occur again in the same object. The first one is {key} on line {line}.",
            texts::count(count, "key")
        ),
    })
}

/// Creates a sentence about something that the user must look at.
pub fn caution(text: impl Into<String>) -> Note {
    Note {
        tone: Tone::Caution,
        text: text.into(),
    }
}

/// Creates a sentence with information.
pub fn plain(text: impl Into<String>) -> Note {
    Note {
        tone: Tone::Plain,
        text: text.into(),
    }
}
