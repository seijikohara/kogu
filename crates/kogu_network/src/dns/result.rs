//! The result of a search.

use std::{collections::BTreeSet, io, time::Duration};

use hickory_proto::{
    op::ResponseCode,
    rr::{RData, Record, RecordType},
};
use kogu_tool::{Cell, Column, Fact, Language, Problem, Report, Table, Text, Tone, format};

use super::{
    Question,
    query::{Answer, Protocol},
    record::{host, meaning, value},
};
use crate::shell;

/// Describes the answers to all questions.
///
/// # Errors
///
/// Returns a problem if no server answered a question.
pub fn report(
    question: &Question,
    server: &str,
    results: Vec<(RecordType, io::Result<Answer>)>,
) -> Result<Report, Problem> {
    let mut failures = Vec::new();
    let mut answers = Vec::new();
    for (record, result) in results {
        match result {
            Ok(answer) => match answer.message.metadata.response_code {
                ResponseCode::NoError | ResponseCode::NXDomain => answers.push(answer),
                code => failures.push((record, Some(code_name(code)))),
            },
            Err(_) => failures.push((record, None)),
        }
    }
    let Some(first) = answers.first() else {
        return Err(problem(
            server,
            failures.first().and_then(|(_, code)| code.clone()),
        ));
    };

    let records = distinct(&answers);
    let types: Vec<_> = answers.iter().map(|answer| answer.record).collect();
    // With an alias, the code applies to the target of the alias.
    let (aliases, missing): (Vec<_>, Vec<_>) = answers
        .iter()
        .filter(|answer| answer.message.metadata.response_code == ResponseCode::NXDomain)
        .partition(|answer| !answer.message.answers.is_empty());
    let missing: Vec<_> = missing.iter().map(|answer| answer.record).collect();
    let is_missing = !missing.is_empty() && records.is_empty();
    let (tone, text) = conclusion(question, &types, records.len(), is_missing);
    let mut report = Report::new().note(tone, text);
    if !aliases.is_empty() {
        let text = "The name is an alias, and the target of the alias does not exist (NXDOMAIN).";
        report = report.note(Tone::Caution, text);
    }
    if !missing.is_empty() && missing.len() < answers.len() - aliases.len() {
        let text = format!(
            "The answers contradict each other. The server returned NXDOMAIN (no such name) for {}, but not for the other types.",
            names(&missing)
        );
        report = report.note(Tone::Caution, text);
    }
    for (record, code) in failures {
        let reason = code.unwrap_or_else(|| "no answer".to_owned());
        let text = format!("The server did not answer the question for {record} ({reason}).");
        report = report.note(Tone::Caution, text);
    }
    let rules = records.iter().filter(|record| {
        matches!(&record.data, RData::TXT(text) if text.to_string().to_ascii_lowercase().starts_with("v=spf1"))
    });
    if rules.count() > 1 {
        let text = "The name has several SPF records. Mail servers treat them as an error.";
        report = report.note(Tone::Caution, text);
    }

    report = report.facts("Answer", facts(&answers, first, is_missing));
    let mut order: Vec<_> = types.clone();
    // An alias can lead to records of a type without a question.
    order.extend(records.iter().map(|record| record.record_type()));
    let mut shown = BTreeSet::new();
    for kind in order {
        if shown.insert(kind) {
            let rows = records.iter().copied();
            let rows: Vec<_> = rows.filter(|record| record.record_type() == kind).collect();
            if !rows.is_empty() {
                report.push(table(kind, &rows));
            }
        }
    }
    let empty: Vec<_> = types
        .iter()
        .filter(|kind| !records.iter().any(|record| record.record_type() == **kind))
        .filter(|kind| !missing.contains(kind))
        .copied()
        .collect();
    if !records.is_empty() && !empty.is_empty() {
        let text = format!("The name has no records of the types {}.", names(&empty));
        report = report.note(Tone::Plain, text);
    }
    report.push(Text::new(
        "dig",
        dig(question, first, &types),
        Language::Shell,
        "dig",
    ));
    Ok(report)
}

/// Returns the names of types with commas.
fn names(types: &[RecordType]) -> String {
    let names: Vec<_> = types.iter().map(ToString::to_string).collect();
    names.join(", ")
}

/// Returns each record once. Several answers contain the same alias.
fn distinct(answers: &[Answer]) -> Vec<&Record> {
    let mut seen = BTreeSet::new();
    let records = answers.iter().flat_map(|answer| &answer.message.answers);
    records
        .filter(|record| {
            let key = (
                record.name.to_ascii().to_ascii_lowercase(),
                record.record_type(),
                value(&record.data),
            );
            seen.insert(key)
        })
        .collect()
}

fn conclusion(
    question: &Question,
    types: &[RecordType],
    amount: usize,
    is_missing: bool,
) -> (Tone, String) {
    let name = &question.label;
    if question.is_address && amount == 0 {
        let text = format!("{name} has no name. The owner of the address wrote no PTR record.");
        return (Tone::Caution, text);
    }
    if is_missing {
        return (Tone::Caution, format!("{name} does not exist (NXDOMAIN)."));
    }
    if amount > 0 {
        let text = format!("{name} has {}.", format::count(amount, "record"));
        return (Tone::Good, text);
    }
    let text = match types {
        [kind] => format!("{name} exists, but it has no record of the type {kind}."),
        _ => format!("{name} exists, but it has no record of the common types."),
    };
    (Tone::Caution, text)
}

fn facts(answers: &[Answer], first: &Answer, is_missing: bool) -> Vec<Fact> {
    let mut servers: Vec<_> = answers
        .iter()
        .map(|answer| answer.server.to_string())
        .collect();
    servers.sort_unstable();
    servers.dedup();
    let longest = answers.iter().map(|answer| answer.time).max();
    let is_tcp = answers
        .iter()
        .any(|answer| answer.protocol == Protocol::Tcp);
    let confirmed: Vec<_> = answers
        .iter()
        .filter(|answer| answer.message.metadata.authentic_data)
        .map(|answer| answer.record.to_string())
        .collect();
    let security = if confirmed.len() == answers.len() {
        Fact::new("DNSSEC", "Confirmed")
            .tone(Tone::Good)
            .note("The server checked the signatures.")
    } else if confirmed.is_empty() {
        Fact::new("DNSSEC", "Not confirmed")
            .note("The domain has no signatures, or the server does not check them.")
    } else {
        Fact::new("DNSSEC", "Partly confirmed")
            .tone(Tone::Caution)
            .note(format!("Only for {}", confirmed.join(", ")))
    };
    let mut facts = vec![
        Fact::new("Server", servers.join(", ")),
        Fact::new("Time", format::duration(longest.unwrap_or(Duration::ZERO))),
        Fact::new("Protocol", if is_tcp { "TCP" } else { "UDP" }),
        security,
    ];
    if first.message.metadata.authoritative {
        facts.push(Fact::new("Authority", "The server manages the domain"));
    }
    let zone = first
        .message
        .authorities
        .iter()
        .find(|record| record.record_type() == RecordType::SOA);
    if let Some(zone) = zone.filter(|_| is_missing || first.message.answers.is_empty()) {
        facts.push(Fact::new("Zone", host(&zone.name)));
    }
    facts
}

fn table(kind: RecordType, records: &[&Record]) -> Table {
    let mut columns = vec![
        Column::code("Name"),
        Column::number("TTL (seconds)"),
        Column::code("Value"),
    ];
    let meanings: Vec<_> = records
        .iter()
        .map(|record| meaning(&record.name, &record.data))
        .collect();
    let has_meaning = meanings.iter().any(|meaning| !meaning.is_empty());
    if has_meaning {
        columns.push(Column::new("Meaning"));
    }
    let rows = records.iter().zip(meanings).map(|(record, meaning)| {
        let time = format::number(u64::from(record.ttl));
        let mut row = vec![
            Cell::from(host(&record.name)),
            Cell::ordered(time, f64::from(record.ttl)),
            Cell::from(value(&record.data)),
        ];
        if has_meaning {
            row.push(Cell::from(meaning));
        }
        row
    });
    Table {
        title: kind.to_string(),
        columns,
        rows: rows.collect(),
    }
}

/// Returns the command that asks the same questions.
fn dig(question: &Question, first: &Answer, types: &[RecordType]) -> String {
    const PORT: u16 = 53;
    let mut words = vec!["dig".to_owned(), format!("@{}", first.server.ip())];
    if first.server.port() != PORT {
        words.push(format!("-p {}", first.server.port()));
    }
    if question.is_address {
        words.push(format!("-x {}", question.label));
    } else {
        let name = shell::quote(&host(&question.name));
        words.extend(types.iter().map(|kind| format!("{name} {kind}")));
    }
    format!("{}\n", words.join(" "))
}

/// Returns the name that `dig` shows for a code.
fn code_name(code: ResponseCode) -> String {
    match code {
        ResponseCode::FormErr => "FORMERR".to_owned(),
        ResponseCode::ServFail => "SERVFAIL".to_owned(),
        ResponseCode::NotImp => "NOTIMP".to_owned(),
        ResponseCode::Refused => "REFUSED".to_owned(),
        ResponseCode::NotAuth => "NOTAUTH".to_owned(),
        other => format!("code {}", u16::from(other)),
    }
}

/// Describes why no question has an answer.
fn problem(server: &str, code: Option<String>) -> Problem {
    let Some(code) = code else {
        return Problem::new(format!("{server} did not answer."))
            .hint("Check the network connection of your Mac, or select another resolver.");
    };
    let hint = if code == "SERVFAIL" {
        "Try another resolver. The servers of the domain can be down, or a DNSSEC signature can be wrong."
    } else {
        "Select another resolver."
    };
    Problem::new(format!(
        "{server} did not answer the question. It returned {code}."
    ))
    .hint(hint)
}
