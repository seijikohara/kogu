//! The parts of a MIME type and of the header `Content-Type`.

use kogu_tool::Problem;

use crate::address::shorten;

/// The first parts that the registry of the IANA contains.
const TOP_LEVELS: &[&str] = &[
    "application",
    "audio",
    "example",
    "font",
    "haptics",
    "image",
    "message",
    "model",
    "multipart",
    "text",
    "video",
];
/// The only usual type with `x-` that the registry of the IANA contains.
const REGISTERED_FORM: &str = "application/x-www-form-urlencoded";
const HEADER: &str = "content-type:";
const HINT: &str = "Type a type such as text/html; charset=utf-8.";

/// A type with its parameters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaType {
    /// The type without parameters, in lowercase.
    pub name: String,
    /// The names in lowercase and the values.
    pub parameters: Vec<(String, String)>,
}

impl MediaType {
    /// Returns the part after the slash.
    pub fn subtype(&self) -> &str {
        self.name.split_once('/').map_or("", |(_, subtype)| subtype)
    }

    /// Returns the part after the last plus sign, such as `json`.
    pub fn suffix(&self) -> Option<&str> {
        self.subtype().rsplit_once('+').map(|(_, suffix)| suffix)
    }

    /// Returns whether the registry contains the first part.
    pub fn has_known_top_level(&self) -> bool {
        starts_with_top_level(&self.name)
    }

    /// Returns the part of the registry for the name (RFC 6838, section 3).
    pub fn tree(&self) -> &'static str {
        let subtype = self.subtype();
        if subtype.starts_with("vnd.") {
            "Vendor"
        } else if subtype.starts_with("prs.") {
            "Personal"
        } else if (subtype.starts_with("x.") || subtype.starts_with("x-"))
            && self.name != REGISTERED_FORM
        {
            "Not registered"
        } else {
            "Standards"
        }
    }
}

/// Returns whether a text starts with a registered first part and a slash.
fn starts_with_top_level(text: &str) -> bool {
    text.split_once('/')
        .is_some_and(|(first, _)| TOP_LEVELS.contains(&first.to_ascii_lowercase().as_str()))
}

/// Returns whether a text has the form of a type or of a header, even if it is wrong.
pub fn is_candidate(text: &str) -> bool {
    header_length(text) > 0
        || text.contains(';')
        || (starts_with_top_level(text) && !text.ends_with(['/', '*']))
}

/// Returns the length of the name of the header at the start of a text.
fn header_length(text: &str) -> usize {
    let start = text.get(..HEADER.len());
    match start {
        Some(start) if start.eq_ignore_ascii_case(HEADER) => HEADER.len(),
        _ => 0,
    }
}

/// Returns whether RFC 9110, section 5.6.2, permits the character in a name.
fn is_token(character: char) -> bool {
    character.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(character)
}

/// The part of a text without spaces at both ends, with its position.
fn trim(text: &str, start: usize, end: usize) -> (usize, &str) {
    let part = &text[start..end];
    let trimmed = part.trim_start();
    (start + part.len() - trimmed.len(), trimmed.trim_end())
}

/// Reads a type with its parameters. The text can start with `Content-Type:`.
///
/// # Errors
///
/// Returns a problem that explains the wrong part. Its place belongs to `text`.
pub fn parse(text: &str) -> Result<MediaType, Problem> {
    let start = header_length(text);
    let end = text[start..].find(';').map_or(text.len(), |at| start + at);
    let (place, name) = trim(text, start, end);
    let place = place..place + name.len();
    let shown = shorten(name);
    let wrong = |message: String| Err(Problem::new(message).hint(HINT).at(place.clone()));
    let Some((first, second)) = name.split_once('/') else {
        return wrong(format!("\"{shown}\" is not a MIME type."));
    };
    if second.is_empty() {
        return wrong("The subtype after the slash is missing.".to_owned());
    }
    if first.is_empty() || !first.chars().chain(second.chars()).all(is_token) {
        return wrong(format!("\"{shown}\" is not a MIME type."));
    }
    let mut parameters = Vec::new();
    let mut position = end;
    while position < text.len() {
        // The position is at a semicolon.
        let start = position + 1;
        let (parameter, next) = parameter(text, start)?;
        parameters.extend(parameter);
        position = next;
    }
    Ok(MediaType {
        name: name.to_ascii_lowercase(),
        parameters,
    })
}

/// A parameter, or `None` between two semicolons.
type Parameter = Option<(String, String)>;

/// Reads a parameter, and returns it with the position of the next semicolon.
fn parameter(text: &str, start: usize) -> Result<(Parameter, usize), Problem> {
    let rest = &text[start..];
    let end = rest.find(';').map_or(text.len(), |at| start + at);
    let Some(equals) = text[start..end].find('=').map(|at| start + at) else {
        let (place, name) = trim(text, start, end);
        if name.is_empty() {
            return Ok((None, end));
        }
        let message = format!("The parameter {} has no value.", shorten(name));
        return Err(Problem::new(message)
            .hint("Write a parameter as name=value.")
            .at(place..place + name.len()));
    };
    let (place, name) = trim(text, start, equals);
    if name.is_empty() || !name.chars().all(is_token) {
        let message = format!("\"{}\" is not the name of a parameter.", shorten(name));
        return Err(Problem::new(message)
            .hint("Write a parameter as name=value.")
            .at(place..place + name.len()));
    }
    let name = name.to_ascii_lowercase();
    let after = &text[equals + 1..];
    let value_start = text.len() - after.trim_start().len();
    if text[value_start..].starts_with('"') {
        let (value, next) = quoted(text, value_start)?;
        let next_semicolon = text[next..].find(';').map_or(text.len(), |at| next + at);
        let (place, extra) = trim(text, next, next_semicolon);
        if !extra.is_empty() {
            return Err(Problem::new("A text follows the quotation mark.")
                .hint("Separate two parameters with a semicolon.")
                .at(place..place + extra.len()));
        }
        return Ok((Some((name, value)), next_semicolon));
    }
    let (place, value) = trim(text, equals + 1, end);
    let place = place..place + value.len();
    if value.is_empty() {
        let message = format!("The parameter {} has no value.", shorten(&name));
        return Err(Problem::new(message)
            .hint("Write a parameter as name=value.")
            .at(place));
    }
    if let Some(wrong) = value.chars().find(|c| !is_token(*c)) {
        let character = match wrong {
            ' ' => "a space".to_owned(),
            other => format!("the character {other:?}"),
        };
        let message = format!("The value of {} contains {character}.", shorten(&name));
        return Err(Problem::new(message)
            .hint("Put the value in quotation marks.")
            .at(place));
    }
    Ok((Some((name, value.to_owned())), end))
}

/// Reads a value in quotation marks, and returns it with the position after it.
fn quoted(text: &str, start: usize) -> Result<(String, usize), Problem> {
    let mut value = String::new();
    let mut characters = text[start..].char_indices().skip(1);
    while let Some((index, character)) = characters.next() {
        match character {
            '"' => return Ok((value, start + index + 1)),
            '\\' => value.extend(characters.next().map(|(_, character)| character)),
            other => value.push(other),
        }
    }
    Err(
        Problem::new("The quotation mark at the end of the value is missing.")
            .hint("Add a quotation mark after the value.")
            .at(start..text.len()),
    )
}
