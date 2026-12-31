//! The tool that sends HTTP requests.

mod code;
#[cfg(test)]
mod comparison;
mod cookie;
mod curl;
mod decode;
mod options;
pub mod request;
mod result;
mod send;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use kogu_tool::{
    Choice, Clip, Confidence, Control, Field, Group, Info, Input, Language, Pair, Problem,
    Recognition, Report, Tone, Tool, Trigger, Wants,
};
use url::Url;

use crate::{
    runtime,
    trust::{self, AcceptAll},
};
use request::{KEY_HEADER, Request};

static INFO: Info = Info {
    id: "http",
    name: "HTTP Request",
    summary: "Send HTTP requests, and read the answers",
    group: Group::Network,
    keywords: &[
        "rest", "api", "curl", "get", "post", "graphql", "headers", "fetch",
    ],
    icon: "send",
    contacts: Some(
        "Kogu contacts the server of the URL, and the servers of its redirects, after a click on Send. macOS can contact the authority of the certificate.",
    ),
};

const REQUEST: &str = "request";
const CODE: &str = "code";
const MODES: &[Choice] = &[Choice::new(REQUEST, "Request"), Choice::new(CODE, "Code")];
const METHODS: &[Choice] = &[
    Choice::new("GET", "GET"),
    Choice::new("POST", "POST"),
    Choice::new("PUT", "PUT"),
    Choice::new("PATCH", "PATCH"),
    Choice::new("DELETE", "DELETE"),
    Choice::new("HEAD", "HEAD"),
    Choice::new("OPTIONS", "OPTIONS"),
];
const AUTHENTICATIONS: &[Choice] = &[
    Choice::new("none", "None"),
    Choice::new("bearer", "Bearer token"),
    Choice::new("basic", "Basic"),
    Choice::new("key", "API key"),
];
const BODY_KINDS: &[Choice] = &[
    Choice::new("none", "None"),
    Choice::new("json", "JSON"),
    Choice::new("form", "Form"),
    Choice::new("text", "Text"),
    Choice::new("file", "File"),
];
const HEADER_NAMES: &[&str] = &[
    "Accept",
    "Accept-Encoding",
    "Accept-Language",
    "Authorization",
    "Cache-Control",
    "Content-Type",
    "Cookie",
    "If-Modified-Since",
    "If-None-Match",
    "Origin",
    "Range",
    "Referer",
    "User-Agent",
    "X-Requested-With",
];
const HEADER_VALUES: &[&str] = &[
    "application/json",
    "application/x-www-form-urlencoded",
    "application/xml",
    COMPRESSION,
    "no-cache",
    "text/html",
    "text/plain",
    "*/*",
];
/// The value of the header `Accept-Encoding` with all methods that Kogu can decompress.
const COMPRESSION: &str = "gzip, deflate, br, zstd";
/// The field for the parts of a pasted command that Kogu cannot send. Each line has one part.
const UNSUPPORTED: &str = "unsupported";
/// The value for the parts of a pasted command that do not change the request. The value has
/// no field.
const UNUSED: &str = "unused";
/// The time limit of a request, in seconds.
const TIMEOUT: i64 = 30;
/// The highest time limit, in seconds. A slow report can need some minutes.
const TIMEOUT_LIMIT: i64 = 600;
/// The longest URL that the start page recognizes, in bytes. Most servers reject a longer
/// one.
const URL_LIMIT: usize = 8192;
/// The longest command that the start page reads, in bytes.
const COMMAND_LIMIT: usize = 1_000_000;

/// Sends HTTP requests.
#[derive(Debug)]
pub struct Http;

impl Tool for Http {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn modes(&self) -> &'static [Choice] {
        MODES
    }

    fn fields(&self, input: &Input) -> Vec<Field> {
        let is_code = input.mode() == CODE;
        let mut fields = Vec::new();
        if is_code {
            fields.push(Field::choice("to", "Language", code::LANGUAGES));
        }
        if !input.is_empty(UNSUPPORTED) {
            fields.push(
                Field::text(UNSUPPORTED, "Not in the request", Language::Plain)
                    .help("Kogu cannot send the listed parts of the pasted command.")
                    .optional(),
            );
        }
        fields.extend([
            Field::choice("method", "Method", METHODS),
            Field::line("url", "URL").hint("https://api.example.com/users"),
            Field::choice("authentication", "Authentication", AUTHENTICATIONS),
        ]);
        match input.choice("authentication") {
            "bearer" => fields.push(Field::secret("token", "Token")),
            "basic" => fields.extend([
                Field::line("user", "User name"),
                Field::secret("password", "Password").optional(),
            ]),
            "key" => fields.extend([
                Field::line("key_header", "Header of the key").prefill(KEY_HEADER),
                Field::secret("key", "API key"),
            ]),
            _ => {}
        }
        fields.push(
            Field::pairs("headers", "Headers", HEADER_NAMES, HEADER_VALUES).help(
                "Kogu adds Host, User-Agent, Accept, and the type and the length of the body.",
            ),
        );
        fields.push(Field::choice("body_kind", "Body", BODY_KINDS));
        match input.choice("body_kind") {
            "json" => fields.push(Field::content("body", "JSON", Language::Json).optional()),
            "text" => fields.push(Field::content("body", "Text", Language::Plain).optional()),
            "form" => fields.push(Field::pairs("form", "Form", &[], &[])),
            "file" => fields.push(Field::paths("file", "File", Wants::File)),
            _ => {}
        }
        fields.push(Field::switch("follows_redirects", "Follow redirects", true));
        if !is_code {
            fields.push(Field::number(
                "timeout",
                "Timeout (seconds)",
                TIMEOUT,
                1,
                TIMEOUT_LIMIT,
            ));
        }
        fields.push(Field::switch(
            "checks_certificate",
            "Check certificate",
            true,
        ));
        fields
    }

    fn trigger(&self, input: &Input) -> Trigger {
        if input.mode() == CODE {
            Trigger::Live
        } else {
            Trigger::Request { label: "Send" }
        }
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        let unsupported: Vec<_> = input
            .text(UNSUPPORTED)
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect();
        let unsupported = unsupported.join(", ");
        let unused = input.text(UNUSED);
        if input.mode() == CODE {
            let request = Request::read(input)?;
            let mut report = code::report(&request, input.choice("to"));
            if !unsupported.is_empty() {
                let text = format!(
                    "The code does not contain some parts of the pasted command: {unsupported}."
                );
                report = report.note(Tone::Caution, text);
            }
            return Ok(with_unused(report, unused));
        }
        if !unsupported.is_empty() {
            return Err(Problem::new(format!(
                "The command contains parts that Kogu cannot send: {unsupported}."
            ))
            .hint("Add them to the request below, and clear the field Not in the request.")
            .in_field(UNSUPPORTED));
        }
        let request = Request::read(input)?;
        let verifier = if request.checks_certificate {
            trust::system()?
        } else {
            Arc::new(AcceptAll::new())
        };
        let answer = runtime::run(control, send::send(request.clone(), verifier, control))?;
        Ok(with_unused(result::report(&request, answer), unused))
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Text(text) = clip else {
            return None;
        };
        if curl::is_curl(text) && text.len() <= COMMAND_LIMIT {
            let import = curl::import(text)?;
            let description = format!("cURL command, {}", import.description);
            return Some(Recognition::new(
                Confidence::Certain,
                description,
                import.input,
            ));
        }
        let is_url = text.len() <= URL_LIMIT
            && (text.starts_with("http://") || text.starts_with("https://"))
            && !text.contains(char::is_whitespace);
        if !is_url {
            return None;
        }
        let url = Url::parse(text).ok()?;
        let description = format!("URL to request, {}", url.host_str()?);
        let input = Input::new(REQUEST).with("url", text);
        Some(Recognition::new(Confidence::Possible, description, input))
    }

    fn receive(&self, text: &Arc<str>) -> Option<Input> {
        let import = curl::import(text).map(|import| import.input);
        Some(import.unwrap_or_else(|| {
            let url = text.trim();
            // Only a text with spaces at its ends needs a copy.
            let url = if url.len() == text.len() {
                text.clone()
            } else {
                url.into()
            };
            Input::new(REQUEST).with("url", url)
        }))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        let headers = vec![Pair::new("Accept", "application/json")];
        let input = Input::new(mode)
            .with("url", "https://api.example.com/orders?status=open")
            .with("headers", headers);
        if mode != CODE {
            return Some(input);
        }
        Some(
            input
                .with_choice("method", "POST")
                .with("url", "https://api.example.com/orders")
                .with_choice("authentication", "bearer")
                .with("token", "example-token")
                .with_choice("body_kind", "json")
                .with("body", "{\"item\": \"tea\", \"amount\": 2}"),
        )
    }
}

/// Names the parts of a pasted command that do not change the request.
fn with_unused(report: Report, unused: &str) -> Report {
    if unused.is_empty() {
        return report;
    }
    let text = format!(
        "Kogu did not use some parts of the pasted command, because they do not change the request: {unused}."
    );
    report.note(Tone::Plain, text)
}
