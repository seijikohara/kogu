use std::collections::BTreeSet;

use kogu_tool::{Part, Table, testing};

use super::*;

fn run(text: &str) -> Result<Report, Problem> {
    testing::run(&HttpStatus, Input::new("").with("source", text))
}

fn table(report: &Report) -> Option<&Table> {
    report.parts.iter().find_map(|part| match part {
        Part::Table(table) => Some(table),
        _ => None,
    })
}

fn codes(text: &str) -> Vec<String> {
    let report = run(text).unwrap();
    let rows = &table(&report).unwrap().rows;
    rows.iter().map(|row| row[0].text.clone()).collect()
}

/// The names in the module `http` of Python 3.15, which follow the registry of the IANA.
const NAMES: &[(u16, &str)] = &[
    (100, "Continue"),
    (101, "Switching Protocols"),
    (102, "Processing"),
    (103, "Early Hints"),
    (200, "OK"),
    (201, "Created"),
    (202, "Accepted"),
    (203, "Non-Authoritative Information"),
    (204, "No Content"),
    (205, "Reset Content"),
    (206, "Partial Content"),
    (207, "Multi-Status"),
    (208, "Already Reported"),
    (226, "IM Used"),
    (300, "Multiple Choices"),
    (301, "Moved Permanently"),
    (302, "Found"),
    (303, "See Other"),
    (304, "Not Modified"),
    (305, "Use Proxy"),
    (307, "Temporary Redirect"),
    (308, "Permanent Redirect"),
    (400, "Bad Request"),
    (401, "Unauthorized"),
    (402, "Payment Required"),
    (403, "Forbidden"),
    (404, "Not Found"),
    (405, "Method Not Allowed"),
    (406, "Not Acceptable"),
    (407, "Proxy Authentication Required"),
    (408, "Request Timeout"),
    (409, "Conflict"),
    (410, "Gone"),
    (411, "Length Required"),
    (412, "Precondition Failed"),
    (413, "Content Too Large"),
    (414, "URI Too Long"),
    (415, "Unsupported Media Type"),
    (416, "Range Not Satisfiable"),
    (417, "Expectation Failed"),
    (418, "I'm a Teapot"),
    (421, "Misdirected Request"),
    (422, "Unprocessable Content"),
    (423, "Locked"),
    (424, "Failed Dependency"),
    (425, "Too Early"),
    (426, "Upgrade Required"),
    (428, "Precondition Required"),
    (429, "Too Many Requests"),
    (431, "Request Header Fields Too Large"),
    (451, "Unavailable For Legal Reasons"),
    (500, "Internal Server Error"),
    (501, "Not Implemented"),
    (502, "Bad Gateway"),
    (503, "Service Unavailable"),
    (504, "Gateway Timeout"),
    (505, "HTTP Version Not Supported"),
    (506, "Variant Also Negotiates"),
    (507, "Insufficient Storage"),
    (508, "Loop Detected"),
    (510, "Not Extended"),
    (511, "Network Authentication Required"),
];

#[test]
fn the_registered_codes_have_their_names() {
    for (code, name) in NAMES {
        let status = find(*code).unwrap();
        assert_eq!(status.name, *name, "{code}");
        assert!(status.is_registered, "{code}");
    }
}

#[test]
fn the_texts_follow_the_rules() {
    let all: Vec<_> = statuses().collect();
    let codes: BTreeSet<_> = all.iter().map(|status| status.code).collect();
    assert_eq!(codes.len(), all.len());
    assert!(all.is_sorted_by_key(|status| status.code));
    for status in all {
        for text in [status.meaning, status.cause, status.solution] {
            assert!(text.ends_with('.'), "{}: {text}", status.code);
        }
        let is_document = ["RFC ", "draft-"]
            .iter()
            .any(|start| status.source.starts_with(start));
        assert_eq!(status.is_registered, is_document, "{}", status.code);
    }
}

// RFC 9110, section 15.1, lists the codes. RFC 7725 adds the code 451.
#[test]
fn some_codes_are_cacheable_without_a_header() {
    let codes: Vec<_> = statuses()
        .filter(|status| status.cache == Cache::Default)
        .map(|status| status.code)
        .collect();
    let expected = [
        200, 203, 204, 206, 300, 301, 308, 404, 405, 410, 414, 451, 501,
    ];
    assert_eq!(codes, expected);
    // RFC 6585 forbids the storage of the codes.
    for code in [428, 429, 431, 511] {
        assert_eq!(find(code).unwrap().cache, Cache::Never, "{code}");
    }
}

#[test]
fn an_empty_field_shows_all_codes() {
    let count = statuses().count();
    assert!(count > 80, "{count}");
    assert_eq!(codes("").len(), count);
    assert_eq!(codes("  ").len(), count);
}

#[test]
fn a_code_has_an_explanation() {
    for text in [
        "404",
        " 404 ",
        "HTTP/1.1 404 Not Found",
        "404 Not Found",
        "not found",
        "HTTP 404",
    ] {
        let report = run(text).unwrap();
        assert_eq!(report.fact("Status"), Some("404 Not Found"), "{text}");
        assert_eq!(report.fact("Source"), Some("RFC 9110, section 15.5.5"));
        for name in ["Meaning", "Usual cause", "Solution", "Cache", "Repeat"] {
            assert!(report.fact(name).is_some(), "{name}");
        }
        assert!(table(&report).is_none());
    }
}

#[test]
fn an_unregistered_code_has_a_mark() {
    for code in [
        "499", "520", "521", "522", "523", "524", "525", "526", "527",
    ] {
        let report = run(code).unwrap();
        assert!(
            report.fact("Source").unwrap().contains("not registered"),
            "{code}"
        );
        assert!(matches!(&report.parts[0], Part::Note(note) if note.tone == Tone::Caution));
    }
}

// RFC 9110, section 15, tells clients to use the first code of the class.
#[test]
fn an_unknown_code_has_a_class() {
    let report = run("477").unwrap();
    assert_eq!(report.fact("Class"), Some("Client error"));
    assert!(report.fact("Meaning").unwrap().contains("400"));
    let problem = run("999").unwrap_err();
    assert!(problem.message.contains("999"));
    assert_eq!(problem.field, Some("source"));
}

#[test]
fn words_and_classes_filter_the_table() {
    assert_eq!(codes("gateway"), ["502", "504"].map(str::to_owned));
    let redirects = codes("3xx");
    assert!(redirects.iter().all(|code| code.starts_with('3')));
    assert_eq!(redirects.len(), 9);
    assert_eq!(codes("30").len(), 9);
    assert!(codes("cloudflare").len() >= 8);
    assert_eq!(codes("5XX"), codes("5"));
    let problem = run("xyzzy").unwrap_err();
    assert_eq!(problem.message, "No status contains \"xyzzy\".");
}

#[test]
fn the_start_page_knows_codes() {
    let recognized = |text: &str| {
        let found = HttpStatus.recognize(Clip::Text(text))?;
        Some((found.confidence, found.description))
    };
    let expected = |text: &str| Some((Confidence::Possible, text.to_owned()));
    assert_eq!(recognized("404"), expected("HTTP status 404 Not Found"));
    assert_eq!(recognized("599").unwrap().0, Confidence::Possible);
    assert_eq!(recognized("477"), expected("HTTP status, client error"));
    for text in ["99", "600", "0404", "4040", "40.", "٤٠٤", "+44"] {
        assert_eq!(recognized(text), None, "{text}");
    }
}
