//! Tests for the mode Convert.

use kogu_tool::{Input, Report, Tone};

use super::{notes, run};

fn convert(source: &str, to: &'static str) -> Report {
    run(Input::new("convert")
        .with("source", source)
        .with_choice("to", to))
    .unwrap()
}

/// Returns whether a sentence of the report contains all words.
fn tells(report: &Report, words: &str) -> bool {
    notes(report).iter().any(|(_, text)| text.contains(words))
}

#[test]
fn each_format_becomes_each_other_format() {
    let json = "{\n  \"a\": {\n    \"b\": [\n      \"1.10\",\n      \"x\"\n    ]\n  }\n}";
    let yaml = "a:\n  b:\n    - \"1.10\"\n    - x\n";
    let xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<a>\n  <b>1.10</b>\n  <b>x</b>\n</a>\n";
    let toml = "[a]\nb = [\"1.10\", \"x\"]\n";
    let texts = [("json", json), ("yaml", yaml), ("xml", xml), ("toml", toml)];
    for (from, source) in texts {
        for (to, expected) in texts {
            let report = convert(source, to);
            assert_eq!(report.first_text(), expected, "{from} to {to}");
        }
    }
}

#[test]
fn the_digits_and_the_types_stay() {
    let source = r#"{"a":12345678901234567890,"b":1.10,"c":"1","d":true,"e":null}"#;
    let expected = "a: 12345678901234567890\nb: 1.10\nc: \"1\"\nd: true\ne: null\n";
    let report = convert(source, "yaml");
    assert_eq!(report.first_text(), expected);
    assert_eq!(notes(&report), []);
    let report = convert("a = 2026-12-31\nb = inf", "yaml");
    assert_eq!(report.first_text(), "a: 2026-12-31\nb: .inf\n");
}

#[test]
fn a_note_tells_what_the_result_lost() {
    let report = convert("a: 1 # x\nb: &c !d 2\ne: *c", "json");
    assert!(tells(&report, "comments"));
    assert!(tells(&report, "1 alias "));
    assert!(tells(&report, "1 tag "));
    let report = convert("# x\na = 2026-12-31\nb = nan", "json");
    assert!(tells(&report, "comments"));
    assert!(tells(&report, "1 date "));
    assert!(tells(&report, "1 number "));
    let report = convert("<a b='1'>x<c/><?d?></a>", "json");
    assert!(tells(&report, "start with @"));
    assert!(tells(&report, "all values are texts"));
    assert!(tells(&report, "1 processing instruction "));
    assert!(tells(&report, "1 element "));
    let report = convert(
        r#"{"a":[null,1],"b":null,"c":99999999999999999999}"#,
        "toml",
    );
    assert_eq!(
        report.first_text(),
        "a = [1]\nc = \"99999999999999999999\"\n"
    );
    assert!(tells(&report, "2 null values"));
    assert!(tells(&report, "1 whole number "));
    let report = convert(r#"{"a":null,"b c":1,"d":[]}"#, "xml");
    assert!(tells(&report, "1 null value "));
    assert!(tells(&report, "1 key "));
    assert!(tells(&report, "1 empty list "));
    let report = convert(r#"{"a":1,"a":2}"#, "yaml");
    assert_eq!(report.first_text(), "a: 2\n");
    assert_eq!(notes(&report)[0].0, Tone::Caution);
}

#[test]
fn several_documents_stay_in_yaml_and_become_a_list_elsewhere() {
    let source = "a: 1\n---\n- 2\n";
    assert_eq!(convert(source, "yaml").first_text(), "a: 1\n---\n- 2\n");
    let report = convert(source, "json");
    let expected = "[\n  {\n    \"a\": 1\n  },\n  [\n    2\n  ]\n]";
    assert_eq!(report.first_text(), expected);
    assert!(tells(&report, "2 documents"));
}

#[test]
fn toml_needs_keys_at_the_top() {
    let input = Input::new("convert")
        .with("source", "[1]")
        .with_choice("to", "toml");
    let problem = run(input).unwrap_err();
    assert_eq!(
        problem.message,
        "TOML needs keys at the top, and the content is a list."
    );
}
