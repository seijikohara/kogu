//! Tests for the mode Format.

use std::fs;

use kogu_tool::{Input, Tone};

use super::{notes, run};

fn input(source: &str) -> Input {
    Input::new("format").with("source", source)
}

#[test]
fn each_format_keeps_its_numbers() {
    let cases = [
        (
            "{\"b\":12345678901234567890,\"a\":1.10}",
            "{\n  \"b\": 12345678901234567890,\n  \"a\": 1.10\n}",
        ),
        (
            "b:   12345678901234567890\na: 1.10",
            "b: 12345678901234567890\na: 1.10\n",
        ),
        ("b=1_000\na=1.10", "b = 1_000\na = 1.10\n"),
        ("<b><a>1.10</a>\n</b>", "<b>\n  <a>1.10</a>\n</b>\n"),
    ];
    for (source, expected) in cases {
        let report = run(input(source)).unwrap();
        assert_eq!(report.first_text(), expected);
        assert_eq!(notes(&report), []);
    }
}

#[test]
fn the_keys_can_have_an_order() {
    let sorted = |source: &str| {
        let input = input(source)
            .with("sorts_keys", true)
            .with_choice("style", "compact");
        run(input).unwrap()
    };
    let report = sorted(r#"{"b":[{"d":1,"c":2}],"a":3}"#);
    assert_eq!(report.first_text(), r#"{"a":3,"b":[{"c":2,"d":1}]}"#);
    assert_eq!(sorted("b: 1\na: 2").first_text(), "{a: 2, b: 1}\n");
    let report = sorted("b: &x 1\na: *x");
    assert_eq!(report.first_text(), "{b: &x 1, a: *x}\n");
    assert_eq!(notes(&report)[0].0, Tone::Caution);
}

#[test]
fn the_facts_describe_the_content() {
    let report = run(input("{\"a\": [1, {\"b\": null}], \"c\": \"d\"}\n")).unwrap();
    let fact = |name| report.fact(name).unwrap();
    assert_eq!(fact("Format"), "JSON");
    assert_eq!(
        (fact("Keys"), fact("Values"), fact("Depth")),
        ("3", "3", "3")
    );
    let report = run(input("a: 1\n---\nb: 2")).unwrap();
    assert_eq!(report.fact("Documents"), Some("2"));
    let report = run(input("<a b='1'><c/></a>")).unwrap();
    assert_eq!(report.fact("Elements"), Some("2"));
    assert_eq!(report.fact("Attributes"), Some("1"));
}

#[test]
fn a_note_tells_what_the_tool_removed() {
    let report = run(input("{\"a\": 1, // x\n}")).unwrap();
    let expected =
        "The result is strict JSON without 1 comment and 1 trailing comma of the source.";
    assert_eq!(notes(&report), [(Tone::Plain, expected)]);
    let report = run(input("{\"a\": 1,\n\"a\": 2}")).unwrap();
    let expected =
        "The key a occurs again in the same object on line 2. The result keeps all of them.";
    assert_eq!(notes(&report), [(Tone::Caution, expected)]);
    assert_eq!(report.first_text(), "{\n  \"a\": 1,\n  \"a\": 2\n}");
    let report = run(input("a: 1 # x").with_choice("style", "compact")).unwrap();
    assert_eq!(notes(&report)[0].0, Tone::Caution);
    let report = run(input("a = 1 # x").with_choice("style", "compact")).unwrap();
    assert_eq!(notes(&report)[0].0, Tone::Caution);
}

#[test]
fn a_problem_has_the_place_in_the_field() {
    let problem = run(input("{\"a\" 1}")).unwrap_err();
    assert_eq!(problem.field, Some("source"));
    assert_eq!(problem.place, Some(1..4));
    let problem = run(input("only words")).unwrap_err();
    assert_eq!(
        problem.message,
        "The content has no sign of JSON, YAML, XML, or TOML."
    );
    let report = run(input("only words").with_choice("format", "yaml")).unwrap();
    assert_eq!(report.first_text(), "only words\n");
}

#[test]
fn a_file_has_the_format_of_its_name() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.yaml");
    fs::write(&path, "{\"a\": 1}").unwrap();
    let report = run(Input::new("format").with("source", vec![path])).unwrap();
    assert_eq!(report.first_text(), "{\"a\": 1}\n");
    assert_eq!(report.fact("Format"), Some("YAML"));
}

#[test]
fn a_deep_value_does_not_stop_the_app() {
    for (open, close) in [
        ("[", "]"),
        ("{\"a\":", "}"),
        ("<a>", "</a>"),
        ("- ", ""),
        ("{a: ", "}"),
    ] {
        for levels in [250, 5_000] {
            let source = format!("{}1{}", open.repeat(levels), close.repeat(levels));
            let _ = run(input(&source));
        }
    }
}
