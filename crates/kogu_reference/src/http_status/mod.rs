//! The tool that explains HTTP status codes.

mod client;
mod server;
mod status;
mod success;
mod unregistered;

use kogu_tool::{
    Cell, Clip, Column, Confidence, Control, Fact, Field, Group, Info, Input, Problem, Recognition,
    Report, Table, Tone, Tool,
};

use crate::address::shorten;
#[cfg(test)]
use status::Cache;
use status::{Status, class};

static INFO: Info = Info {
    id: "http-status",
    name: "HTTP Status",
    summary: "Look up HTTP status codes",
    group: Group::Network,
    keywords: &["http", "status code", "404", "500", "redirect", "error"],
    icon: "list-ordered",
    contacts: None,
};

/// Explains HTTP status codes.
#[derive(Debug)]
pub struct HttpStatus;

impl Tool for HttpStatus {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn fields(&self, _: &Input) -> Vec<Field> {
        vec![
            Field::line("source", "Code or words")
                .hint("404, 5xx, or timeout")
                .optional(),
        ]
    }

    fn run(&self, input: &Input, _: &Control) -> Result<Report, Problem> {
        let text = input.text("source").trim();
        let found = match Query::new(text) {
            Query::Code(code) => return one(code),
            Query::Prefix(digits) => with_prefix(&digits),
            Query::Words(words) => with_words(&words),
        };
        match found.as_slice() {
            [] => {
                let message = format!("No status contains \"{}\".", shorten(text));
                Err(Problem::new(message)
                    .hint("Type a code such as 404, or a word such as timeout.")
                    .in_field("source"))
            }
            [status] => Ok(explain(status)),
            statuses => Ok(Report::new().with(table(statuses))),
        }
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Text(text) = clip else {
            return None;
        };
        let code = code(text)?;
        let class = class(code)?;
        let description = match find(code) {
            Some(status) => format!("HTTP status {code} {}", status.name),
            None => format!("HTTP status, {}", class.to_lowercase()),
        };
        let input = Input::new("").with("source", text);
        Some(Recognition::new(Confidence::Possible, description, input))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        Some(Input::new(mode).with("source", "429"))
    }
}

/// What the user looks for.
enum Query {
    Code(u16),
    /// The first digits of the codes.
    Prefix(String),
    /// Lowercase words. An empty list finds all codes.
    Words(Vec<String>),
}

impl Query {
    /// Reads a code, a class such as `4xx`, a status line, or words.
    fn new(text: &str) -> Self {
        if let Some(code) = text.split_whitespace().find_map(code) {
            return Self::Code(code);
        }
        let digits = text.trim_end_matches(['x', 'X']);
        let is_prefix = matches!(digits.len(), 1 | 2)
            && text.len() <= 3
            && digits.bytes().all(|digit| digit.is_ascii_digit());
        if is_prefix {
            return Self::Prefix(digits.to_owned());
        }
        Self::Words(text.split_whitespace().map(str::to_lowercase).collect())
    }
}

/// Reads exactly 3 digits.
fn code(text: &str) -> Option<u16> {
    let is_code = text.len() == 3 && text.bytes().all(|digit| digit.is_ascii_digit());
    text.parse().ok().filter(|_| is_code)
}

/// Returns all codes in ascending order.
fn statuses() -> impl Iterator<Item = &'static Status> {
    let lists = [
        success::CODES,
        client::CODES,
        server::CODES,
        unregistered::CODES,
    ];
    let mut statuses: Vec<_> = lists.into_iter().flatten().collect();
    statuses.sort_by_key(|status| status.code);
    statuses.into_iter()
}

fn find(code: u16) -> Option<&'static Status> {
    statuses().find(|status| status.code == code)
}

fn with_prefix(digits: &str) -> Vec<&'static Status> {
    statuses()
        .filter(|status| status.code.to_string().starts_with(digits))
        .collect()
}

/// Finds the codes with all words in the name. Without such a code, the function also
/// reads the other texts.
fn with_words(words: &[String]) -> Vec<&'static Status> {
    let phrase = words.join(" ");
    if let Some(status) = statuses().find(|status| status.name.to_lowercase() == phrase) {
        return vec![status];
    }
    let select = |text: fn(&Status) -> String| -> Vec<_> {
        let has_all = |status: &&Status| {
            let text = text(status).to_lowercase();
            words.iter().all(|word| text.contains(word))
        };
        statuses().filter(has_all).collect()
    };
    let names = select(|status| status.name.to_owned());
    if !names.is_empty() {
        return names;
    }
    select(|status| {
        let Status {
            name,
            source,
            meaning,
            cause,
            solution,
            ..
        } = status;
        [*name, *source, *meaning, *cause, *solution].join(" ")
    })
}

fn table(statuses: &[&Status]) -> Table {
    let row = |status: &&Status| {
        vec![
            Cell::ordered(status.code.to_string(), f64::from(status.code)),
            status.name.into(),
            status.meaning.into(),
            status.source.into(),
        ]
    };
    Table {
        title: "Status codes".to_owned(),
        columns: vec![
            Column::number("Code"),
            Column::new("Name"),
            Column::new("Meaning"),
            Column::new("Source"),
        ],
        rows: statuses.iter().map(row).collect(),
    }
}

/// Explains a code, also without an entry in the list.
fn one(code: u16) -> Result<Report, Problem> {
    if let Some(status) = find(code) {
        return Ok(explain(status));
    }
    let Some(class) = class(code) else {
        return Err(Problem::new(format!("{code:03} is not an HTTP status."))
            .hint("Type a number from 100 to 599.")
            .in_field("source"));
    };
    let meaning = format!("The code has no known use. {}", fallback(code));
    let facts = vec![
        Fact::new("Status", code.to_string()),
        Fact::new("Class", class),
        Fact::new("Meaning", meaning),
        Fact::new("Source", "RFC 9110, section 15"),
    ];
    Ok(Report::new().facts("Status", facts))
}

/// Returns how a client treats a code that it does not know.
fn fallback(code: u16) -> String {
    let first = code / 100 * 100;
    let name = find(first).map_or("", |status| status.name);
    format!("Clients treat it like {first} {name}.")
}

fn explain(status: &Status) -> Report {
    let code = status.code;
    let mut report = Report::new();
    if !status.is_registered {
        let text = format!(
            "The registry of the IANA does not contain the code {code}. {}",
            fallback(code)
        );
        report = report.note(Tone::Caution, text);
    }
    let facts = vec![
        Fact::new("Status", format!("{code} {}", status.name)),
        Fact::new("Class", class(code).unwrap_or_default()),
        Fact::new("Meaning", status.meaning),
        Fact::new("Usual cause", status.cause),
        Fact::new("Solution", status.solution),
        Fact::new("Source", status.source),
    ];
    let behavior = vec![
        Fact::new("Cache", status.cache.label()).note("whether a cache can store the response"),
        Fact::new("Repeat", status.repeat.label())
            .note("whether the client can send the request again"),
    ];
    report.facts("Status", facts).facts("Behavior", behavior)
}

#[cfg(test)]
mod tests;
