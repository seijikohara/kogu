//! Tests for the start page.

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use kogu_tool::{Clip, Confidence, Tool};

use crate::tool::StructuredData;

fn recognize(text: &str) -> Option<(Confidence, String)> {
    let recognition = StructuredData.recognize(Clip::Text(text))?;
    assert_eq!(recognition.input.text("source"), text);
    Some((recognition.confidence, recognition.description))
}

#[test]
fn a_complete_text_has_a_description() {
    let cases = [
        (
            r#"{"a": 1, "b": {"c": 2}}"#,
            Confidence::Certain,
            "JSON with 3 keys",
        ),
        ("// x\n{\"a\": 1}", Confidence::Certain, "JSON with 1 key"),
        ("[1, 2]", Confidence::Certain, "JSON list with 2 values"),
        (
            "<?xml version='1.0'?><a><b/></a>",
            Confidence::Certain,
            "XML with 2 elements",
        ),
        ("a: 1\nb: 2", Confidence::Likely, "YAML with 2 keys"),
        ("[a]\nb = 1", Confidence::Likely, "TOML with 2 keys"),
        ("a = \"b\"", Confidence::Likely, "TOML with 1 key"),
    ];
    for (text, confidence, description) in cases {
        let expected = Some((confidence, description.to_owned()));
        assert_eq!(recognize(text), expected, "{text}");
    }
}

#[test]
fn other_texts_are_not_structured_data() {
    for text in [
        "12",
        "\"a\"",
        "true",
        "a: 1",
        "Hello, world.",
        "Note: a: b",
        "{",
        "[1,",
        "<a>",
        "a = b",
        "https://example.com/?a=1&b=2",
        "eyJhbGciOiJIUzI1NiJ9.e30.x",
        "10:30",
        "SELECT 1",
        "<3",
    ] {
        assert_eq!(recognize(text), None, "{text}");
    }
}

#[test]
fn a_file_has_the_format_of_its_name() {
    let paths = [PathBuf::from("/missing/a.yml")];
    let recognition = StructuredData.recognize(Clip::Paths(&paths)).unwrap();
    assert_eq!(recognition.description, "YAML file");
    assert_eq!(recognition.input.paths("source"), paths);
    let paths = [PathBuf::from("/missing/a.png")];
    assert_eq!(StructuredData.recognize(Clip::Paths(&paths)), None);
}

#[test]
fn two_files_open_a_comparison() {
    let paths = ["/missing/a.yml", "/missing/b.json"].map(PathBuf::from);
    let recognition = StructuredData.recognize(Clip::Paths(&paths)).unwrap();
    assert_eq!(recognition.description, "YAML file and JSON file");
    assert_eq!(recognition.input.mode(), "compare");
    assert_eq!(recognition.input.paths("source"), &paths[..1]);
    assert_eq!(recognition.input.paths("other"), &paths[1..]);
    let paths = ["/missing/a.yml", "/missing/b.png"].map(PathBuf::from);
    assert_eq!(StructuredData.recognize(Clip::Paths(&paths)), None);
}

/// The time has a large reserve, because the test has no optimization.
#[test]
fn a_long_text_needs_little_time() {
    let words = "word ".repeat(2_000_000);
    let list = format!("[{}1]", "1,".repeat(5_000_000));
    let start = Instant::now();
    assert_eq!(recognize(words.trim()), None);
    let expected = (Confidence::Likely, "JSON, 10.0 MB".to_owned());
    assert_eq!(recognize(&list), Some(expected));
    assert!(
        start.elapsed() < Duration::from_millis(500),
        "{:?}",
        start.elapsed()
    );
}
