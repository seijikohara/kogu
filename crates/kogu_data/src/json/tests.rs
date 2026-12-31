//! Tests for the reader and the writer of JSON.

use kogu_tool::{Control, Problem};

use super::{read::Json, *};
use crate::{
    output::Style,
    value::{Kind, MAX_DEPTH},
};

fn parse(source: &str) -> Result<Json, Problem> {
    read(source, &Control::default())
}

fn format(source: &str, style: Style) -> String {
    write_source(&parse(source).unwrap().root, style, source).text
}

/// Returns the message and the text at the place of the problem.
fn problem(source: &str) -> (String, &str) {
    let problem = parse(source).unwrap_err();
    assert!(
        !problem.hint.is_empty() || source.trim().is_empty(),
        "{source}"
    );
    (problem.message, &source[problem.place.unwrap()])
}

/// The expected text is the output of `python3 -c 'json.dumps(…, indent=2)'`.
#[test]
fn a_formatted_text_has_a_line_for_each_entry() {
    let source = r#" {"a":[1,{"b":null}],"c":{},"d":[],"e":"x"} "#;
    let expected = "{\n  \"a\": [\n    1,\n    {\n      \"b\": null\n    }\n  ],\n  \"c\": {},\n  \"d\": [],\n  \"e\": \"x\"\n}";
    assert_eq!(format(source, Style::TWO), expected);
    assert_eq!(format(source, Style::Tab), expected.replace("  ", "\t"));
    assert_eq!(format(expected, Style::Compact), source.trim());
}

#[test]
fn numbers_and_escapes_keep_their_characters() {
    let source = r#"[12345678901234567890,1.10,-0.0,1E+400,0e-7,"\u00e9\/\ud83d\ude00\ud800"]"#;
    assert_eq!(format(source, Style::Compact), source);
}

#[test]
fn a_text_has_its_escapes_resolved() {
    let json = parse(r#"["\u3042\n\ud83d\ude00\/", "\ud800", "\ud800\u0041", "\udc00"]"#).unwrap();
    let Kind::List(items) = json.root.kind else {
        panic!("the value is no list");
    };
    let texts: Vec<_> = items.into_iter().map(|item| item.kind).collect();
    let expected = ["あ\n😀/", "\u{fffd}", "\u{fffd}A", "\u{fffd}"].map(Kind::text);
    assert_eq!(texts, expected);
    assert_eq!(json.lone_surrogates, 3);
}

#[test]
fn comments_and_trailing_commas_disappear() {
    let source = "\u{feff}// first\r\n{\"a\": /* second */ [1, 2,], // third\n}\n/**/";
    let json = parse(source).unwrap();
    assert_eq!((json.comments, json.trailing_commas), (4, 2));
    assert_eq!(format(source, Style::Compact), r#"{"a":[1,2]}"#);
}

#[test]
fn a_repeated_key_has_a_place() {
    let source = r#"{"a": 1, "b": {"\u0061": 1, "a": 2}, "a": 3}"#;
    let json = parse(source).unwrap();
    let places: Vec<_> = json
        .duplicates
        .iter()
        .map(|duplicate| duplicate.span.start)
        .collect();
    assert_eq!(places, [28, 37]);
    assert_eq!(format(source, Style::Compact), source.replace(' ', ""));
}

#[test]
fn a_problem_tells_what_is_wrong() {
    let cases = [
        ("", "The content has no value.", ""),
        ("{\"a\": 1", "The object has no end.", "{"),
        ("[1, [2, 3]", "The list has no end.", "["),
        ("[1 2]", "A comma is missing before this entry.", "2"),
        ("[1}", "The bracket ] is missing here.", "}"),
        ("[,1]", "A value is missing before the comma.", ","),
        ("{\"a\"}", "The key has no colon.", "\"a\""),
        ("{\"a\": }", "A value is missing before the bracket.", "}"),
        ("{a: 1}", "A key of JSON is in double quotes.", "a"),
        ("{,}", "A key is missing here.", ","),
        ("['a']", "JSON puts a text into double quotes.", "'"),
        ("[NaN]", "JSON has no number NaN.", "NaN"),
        ("[None]", "None is not a JSON value.", "None"),
        ("[\"a]", "The text has no end.", "\""),
        ("[\"a\nb\"]", "The text contains a line break.", "\n"),
        ("[\"a\tb\"]", "The text contains a tab.", "\t"),
        ("[\"\\x\"]", "JSON does not have this escape.", "\\x"),
        ("[\"\\値\"]", "JSON does not have this escape.", "\\値"),
        (
            "[\"\\u12\"]",
            "The escape \\u needs four hexadecimal digits.",
            "\\u",
        ),
        ("[0x1F]", "JSON has no hexadecimal numbers.", "0x1F"),
        ("[/* a", "The comment has no end.", "/*"),
        (
            "1 2",
            "The content continues after the end of the first value.",
            "2",
        ),
    ];
    for (source, message, place) in cases {
        assert_eq!(problem(source), (message.to_owned(), place), "{source}");
    }
    for number in ["01", "-", "1.", ".5", "+1", "1e", "1.e3", "--1", "1_000"] {
        assert!(parse(number).is_err(), "{number}");
    }
}

#[test]
fn the_levels_have_a_limit() {
    let nested = |levels: usize| format!("{}{}", "[".repeat(levels), "]".repeat(levels));
    assert!(parse(&nested(MAX_DEPTH)).is_ok());
    assert!(parse(&nested(MAX_DEPTH + 1)).is_err());
    assert!(parse(&"[".repeat(1_000_000)).is_err());
}

#[test]
fn a_canceled_reader_stops() {
    let control = Control::default();
    control.cancel();
    assert!(read("[]", &control).unwrap_err().is_canceled());
}

/// The escapes are those of `python3 -c 'json.dumps(…, ensure_ascii=False)'`.
#[test]
fn a_new_text_has_only_the_required_escapes() {
    assert_eq!(
        quote("a\"\\/\n\r\t\u{8}\u{c}\u{1}é😀"),
        r#""a\"\\/\n\r\t\b\f\u0001é😀""#
    );
}
