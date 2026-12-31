//! The result of a request.

use std::time::Duration;

use hyper::{
    HeaderMap, StatusCode, Version,
    header::{CONTENT_ENCODING, CONTENT_TYPE},
};
use kogu_tool::{Cell, Column, Fact, Report, Table, Tone, format};

use super::{
    cookie,
    decode::{self, Fault},
    request::{Authentication, Body, Request},
    send::{ANSWER_LIMIT, Answer, Cut, Redirect, Times},
};
use crate::content;

/// The text in place of a secret value.
const HIDDEN: &str = "(hidden)";

/// Describes the answer of a server.
pub fn report(request: &Request, answer: Answer) -> Report {
    let (tone, text) = conclusion(answer.status);
    let mut report = Report::new().note(tone, text);
    for (tone, text) in warnings(request, &answer) {
        report = report.note(tone, text);
    }

    let received = answer.body.len();
    let methods = value(&answer.headers, &CONTENT_ENCODING);
    let decoded = decode::decode(answer.body, &methods, ANSWER_LIMIT);
    let limit = format::bytes(ANSWER_LIMIT as u64);
    if answer.cut == Some(Cut::Broken) {
        let text = "The server closed the connection before the end of the body.";
        report = report.note(Tone::Bad, text);
    } else if answer.cut == Some(Cut::TooLong) || decoded.fault == Some(Fault::TooLong) {
        let text = format!("The body is longer than {limit}. The result contains only its start.");
        report = report.note(Tone::Caution, text);
    } else if let Some(fault) = decoded.fault {
        let text = match fault {
            Fault::Unknown => format!("Kogu cannot decompress the body with the method {methods}."),
            _ => {
                format!("The body is damaged. The server compressed it with the method {methods}.")
            }
        };
        report = report.note(Tone::Caution, text);
    }

    let mut size = Fact::new("Size", format::bytes(decoded.bytes.len() as u64));
    if received != decoded.bytes.len() {
        size = size.note(format!("{} with {methods}", format::bytes(received as u64)));
    }
    let mut facts = vec![
        Fact::new("URL", answer.url.as_str()),
        Fact::new("Server", answer.address.to_string()),
        Fact::new("Version", version(answer.version)),
        size,
    ];
    if let Some(tls) = answer.tls {
        facts.insert(3, Fact::new("TLS", tls));
    }
    report = report.facts("Answer", facts);
    report = report.facts("Time", times(&answer.times));

    let media_type = value(&answer.headers, &CONTENT_TYPE);
    if decoded.bytes.is_empty() {
        report = report.note(Tone::Plain, "The answer has no body.");
    } else {
        content::push(&mut report, "Body", "response", &decoded.bytes, &media_type);
    }
    let headers = answer.headers.iter().map(|(name, value)| {
        let value = String::from_utf8_lossy(value.as_bytes());
        (name.to_string(), Some(value.into_owned()))
    });
    report.push(headers_table("Headers", headers));
    if let Some(cookies) = cookie::table(&answer.headers) {
        report.push(cookies);
    }
    if !answer.redirects.is_empty() {
        report.push(redirects(&answer.redirects));
    }
    let (method, sent) = answer.sent;
    report.push(headers_table(
        &format!("Sent headers ({method})"),
        sent.into_iter(),
    ));
    report
}

/// Returns the value of a header, or an empty text.
fn value(headers: &HeaderMap, name: &hyper::header::HeaderName) -> String {
    let values: Vec<_> = headers
        .get_all(name)
        .iter()
        .map(|value| String::from_utf8_lossy(value.as_bytes()))
        .collect();
    values.join(", ")
}

/// Explains a status in one sentence.
fn conclusion(status: StatusCode) -> (Tone, String) {
    let (tone, meaning) = match status.as_u16() {
        100..=199 => (Tone::Plain, "The server continues the exchange."),
        200..=299 => (Tone::Good, "The request was successful."),
        304 => (Tone::Plain, "The content did not change."),
        300..=399 => (Tone::Plain, "The content has another address."),
        400..=499 => (Tone::Caution, "The server rejects the request."),
        500..=599 => (Tone::Bad, "The server has an error."),
        _ => (Tone::Caution, "HTTP does not define the code."),
    };
    let name = status.canonical_reason().unwrap_or_default();
    let separator = if name.is_empty() { "" } else { " " };
    let text = format!("{}{separator}{name}. {meaning}", status.as_u16());
    (tone, text)
}

fn warnings(request: &Request, answer: &Answer) -> Vec<(Tone, String)> {
    let mut warnings = Vec::new();
    let steps = answer.redirects.iter().map(|redirect| &redirect.from);
    let urls: Vec<_> = steps.chain([&answer.url]).collect();
    if !request.checks_certificate && urls.iter().any(|url| url.scheme() == "https") {
        let text =
            "Kogu did not check the certificate. Another computer can read and change the data.";
        warnings.push((Tone::Bad, text.to_owned()));
    }
    let is_open = request.url.scheme() == "http" && !answer.address.ip().is_loopback();
    if is_open && request.authentication != Authentication::None {
        let text = "Kogu sent the authentication without encryption. Use a URL with https://.";
        warnings.push((Tone::Caution, text.to_owned()));
    }
    if matches!(request.method, "GET" | "HEAD") && request.body != Body::None {
        let text = format!(
            "Many servers ignore the body of a {} request.",
            request.method
        );
        warnings.push((Tone::Caution, text));
    }
    if let Body::Text(text, "application/json") = &request.body
        && serde_json::from_str::<serde::de::IgnoredAny>(text).is_err()
    {
        let text =
            "The body of the request is not valid JSON. Kogu sent the text without a change.";
        warnings.push((Tone::Caution, text.to_owned()));
    }
    let origin = request.url.origin();
    let changes_server = urls.iter().any(|url| url.origin() != origin);
    let has_secret = request.authentication != Authentication::None
        || request
            .headers
            .iter()
            .any(|(name, _)| request.is_secret(name));
    if changes_server && has_secret {
        let text =
            "The redirect leads to another server, so Kogu did not send the authentication to it.";
        warnings.push((Tone::Plain, text.to_owned()));
    }
    if let Some(stop) = &answer.stop {
        warnings.push((Tone::Caution, stop.clone()));
    }
    warnings
}

fn version(version: Version) -> &'static str {
    match version {
        Version::HTTP_09 => "HTTP/0.9",
        Version::HTTP_10 => "HTTP/1.0",
        Version::HTTP_2 => "HTTP/2",
        Version::HTTP_3 => "HTTP/3",
        _ => "HTTP/1.1",
    }
}

fn times(times: &Times) -> Vec<Fact> {
    let fact = |name: &str, time: Duration| Fact::new(name, format::duration(time));
    let mut facts = vec![fact("Total", times.total)];
    facts.extend(times.lookup.map(|time| fact("Name lookup", time)));
    facts.push(fact("Connection", times.connect));
    facts.extend(times.tls.map(|time| fact("TLS", time)));
    facts.push(fact("First byte", times.first_byte).note("after the start of the request"));
    facts
}

fn headers_table(title: &str, headers: impl Iterator<Item = (String, Option<String>)>) -> Table {
    let rows = headers.map(|(name, value)| {
        let value = value.unwrap_or_else(|| HIDDEN.to_owned());
        vec![Cell::from(name), Cell::from(value)]
    });
    Table {
        title: title.to_owned(),
        columns: vec![Column::code("Name"), Column::code("Value")],
        rows: rows.collect(),
    }
}

fn redirects(redirects: &[Redirect]) -> Table {
    let rows = redirects.iter().enumerate().map(|(index, redirect)| {
        vec![
            Cell::ordered((index + 1).to_string(), index as f64),
            Cell::from(redirect.status.as_str()),
            Cell::from(redirect.from.as_str()),
            Cell::from(redirect.to.as_str()),
        ]
    });
    Table {
        title: "Redirects".to_owned(),
        columns: vec![
            Column::number("Number"),
            Column::number("Status"),
            Column::code("From"),
            Column::code("To"),
        ],
        rows: rows.collect(),
    }
}
