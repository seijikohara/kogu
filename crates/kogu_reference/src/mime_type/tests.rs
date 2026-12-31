use kogu_tool::{Part, Table, testing};

use super::*;

fn run(text: &str) -> Result<Report, Problem> {
    testing::run(&MimeType, Input::new("").with("source", text))
}

fn table(report: &Report) -> &Table {
    let table = report.parts.iter().find_map(|part| match part {
        Part::Table(table) => Some(table),
        _ => None,
    });
    table.unwrap()
}

fn types(text: &str) -> Vec<String> {
    let report = run(text).unwrap();
    let rows = table(&report).rows.iter();
    rows.map(|row| row[0].text.clone()).collect()
}

// The registry of the IANA contains the types, except for TypeScript and JSON Lines.
#[test]
fn an_extension_has_its_type_in_the_first_row() {
    let cases = [
        ("png", "image/png"),
        (".PNG", "image/png"),
        ("photo.final.jpg", "image/jpeg"),
        ("js", "text/javascript"),
        ("mjs", "text/javascript"),
        ("json", "application/json"),
        ("yaml", "application/yaml"),
        ("woff2", "font/woff2"),
        ("wasm", "application/wasm"),
        ("webp", "image/webp"),
        ("avif", "image/avif"),
        ("md", "text/markdown"),
        ("csv", "text/csv"),
        ("ts", "application/typescript"),
        ("zip", "application/zip"),
        ("jsonl", "application/jsonl"),
        ("parquet", "application/vnd.apache.parquet"),
        (
            "xlsx",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ),
        ("/home/user/index.html", "text/html"),
    ];
    for (text, expected) in cases {
        assert_eq!(types(text)[0], expected, "{text}");
    }
}

#[test]
fn an_empty_field_shows_all_types() {
    let all = types("");
    assert!(all.len() > 500, "{}", all.len());
    assert!(all.is_sorted());
    assert!(all.iter().all(|name| parts::parse(name).is_ok()));
}

#[test]
fn words_filter_the_table() {
    let found = types("spreadsheet");
    assert!(
        found.contains(&"application/vnd.ms-excel".to_owned()),
        "{found:?}"
    );
    let images = types("image/*");
    assert!(images.len() > 30 && images.iter().all(|name| name.starts_with("image/")));
    let problem = run("xyzzy").unwrap_err();
    assert_eq!(
        problem.message,
        "No type and no extension contains \"xyzzy\"."
    );
    assert_eq!(problem.field, Some("source"));
}

#[test]
fn a_type_has_its_extensions() {
    let report = run("image/jpeg").unwrap();
    assert_eq!(report.fact("Type"), Some("image/jpeg"));
    assert!(report.fact("Extensions").unwrap().starts_with(".jpg"));
    assert_eq!(report.fact("Compressible"), Some("No"));
    let report = run("application/problem+json").unwrap();
    assert_eq!(report.fact("Structure"), Some("JSON"));
    assert_eq!(report.fact("Compressible"), Some("Yes"));
    let report = run("application/vnd.example.v2+xml").unwrap();
    assert_eq!(report.fact("Registration"), Some("Vendor"));
    assert_eq!(report.fact("Structure"), Some("XML"));
    // The registry of the IANA contains the type for forms.
    let report = run("application/x-www-form-urlencoded").unwrap();
    assert_eq!(report.fact("Registration"), Some("Standards"));
}

/// The package `mime-db` 1.54.0 marks the types from the registry of the IANA. RFC 9239
/// registers the obsolete names for JavaScript. The registry had no row for the types that
/// are not registered.
#[test]
fn only_a_verified_type_is_a_standard() {
    let cases = [
        ("text/html", "Standards"),
        ("application/javascript", "Standards"),
        ("application/graphql-response+json", "Not registered"),
        ("application/grpc", "Not registered"),
        ("application/openapi+json", "Not registered"),
        ("application/openapi+yaml", "Not registered"),
        ("audio/wav", "Not registered"),
        ("text/event-stream", "Not registered"),
        ("application/schema+json", "Not registered"),
        ("application/x-tar", "Not registered"),
        ("application/x-unknown", "Not registered"),
        ("application/protobuf", "Unknown"),
        ("application/example-of-kogu", "Unknown"),
    ];
    for (name, expected) in cases {
        let report = run(name).unwrap();
        assert_eq!(report.fact("Registration"), Some(expected), "{name}");
        let description = report.fact("Description").unwrap_or_default();
        let is_named = description.ends_with("not registered");
        assert!(expected != "Standards" || !is_named, "{name}");
    }
    // The sentence and the row cannot contradict each other.
    for (name, entry) in catalog::entries() {
        if entry.description.ends_with("not registered") {
            let report = run(name).unwrap();
            assert_eq!(
                report.fact("Registration"),
                Some("Not registered"),
                "{name}"
            );
        }
    }
}

// RFC 9110, section 8.3.1, has the rules and the examples.
#[test]
fn a_header_has_parts() {
    for text in [
        "text/html; charset=utf-8",
        "Content-Type: Text/HTML;Charset=\"utf-8\"",
        "content-type:text/html ; charset=utf-8;",
    ] {
        let report = run(text).unwrap();
        assert_eq!(report.fact("Type"), Some("text/html"), "{text}");
        assert_eq!(report.fact("charset"), Some("utf-8"), "{text}");
    }
    let report = run(r#"multipart/form-data; boundary="a;b\"c""#).unwrap();
    assert_eq!(report.fact("boundary"), Some("a;b\"c"));
}

#[test]
fn a_wrong_header_has_a_place() {
    let cases = [
        (
            "text/html; charset",
            "The parameter charset has no value.",
            11..18,
        ),
        (
            "text/html; charset=\"utf-8",
            "The quotation mark at the end of the value is missing.",
            19..25,
        ),
        (
            "text/html; charset=a b",
            "The value of charset contains a space.",
            19..22,
        ),
        (
            "text/; charset=utf-8",
            "The subtype after the slash is missing.",
            0..5,
        ),
        (
            "Content-Type: text html; a=b",
            "\"text html\" is not a MIME type.",
            14..23,
        ),
    ];
    for (text, message, place) in cases {
        let problem = run(text).unwrap_err();
        assert_eq!(problem.message, message);
        assert_eq!(problem.place, Some(place), "{text}");
        assert_eq!(problem.field, Some("source"));
    }
}

#[test]
fn the_start_page_knows_types() {
    let recognized = |text: &str| {
        let found = MimeType.recognize(Clip::Text(text))?;
        assert!(run(found.input.text("source")).is_ok());
        Some((found.confidence, found.description))
    };
    let expected = |text: &str| Some((Confidence::Likely, text.to_owned()));
    assert_eq!(recognized("image/png"), expected("MIME type, PNG image"));
    let header = recognized("text/html; charset=utf-8");
    assert_eq!(header, expected("MIME type, HTML page"));
    let vendor = recognized("application/vnd.example+json");
    assert_eq!(vendor, expected("MIME type"));
    for text in [
        "png",
        "a/b",
        "src/main",
        "text/",
        "text/html/a",
        "1/2",
        "image/a b",
        "text/html\nx",
    ] {
        assert_eq!(recognized(text), None, "{text}");
    }
}
