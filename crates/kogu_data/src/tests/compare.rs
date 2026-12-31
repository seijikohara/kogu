//! Tests for the mode Compare.

use kogu_tool::{Input, Part, Report, Tone};

use super::{notes, run};

fn compare(left: &str, right: &str) -> Report {
    run(Input::new("compare")
        .with("source", left)
        .with("other", right))
    .unwrap()
}

fn rows(report: &Report) -> Vec<String> {
    let table = report.parts.iter().find_map(|part| match part {
        Part::Table(table) => Some(table),
        _ => None,
    });
    let rows = table.into_iter().flat_map(|table| &table.rows);
    rows.map(|row| {
        let texts: Vec<_> = row.iter().map(|cell| cell.text.as_str()).collect();
        texts.join(" ")
    })
    .collect()
}

#[test]
fn all_formats_can_have_the_same_values() {
    let texts = [
        r#"{"shop":{"open":"2026-12-31","items":["1","x"]}}"#,
        "shop:\n  items: ['1', x]\n  open: 2026-12-31\n",
        "[shop]\nitems = [\"1\", \"x\"]\nopen = 2026-12-31\n",
        "<shop><open>2026-12-31</open><items>1</items><items>x</items></shop>",
    ];
    for left in texts {
        for right in texts {
            let report = compare(left, right);
            assert_eq!(report.parts.len(), notes(&report).len(), "{left} {right}");
            assert_eq!(notes(&report)[0].0, Tone::Good, "{left} {right}");
        }
    }
}

#[test]
fn a_table_shows_the_differences() {
    let report = compare(
        "{\"a\":1,\"b\":[1.10],\"c\":0}",
        "a: 2\nb: [1.1, 3]\nd: x\n",
    );
    let expected = [
        "$.a 1 2 Changed",
        "$.b[1]  3 Added",
        "$.c 0  Removed",
        "$.d  \"x\" Added",
    ];
    assert_eq!(rows(&report), expected);
    let expected = (
        Tone::Caution,
        "4 differences: 1 changed, 2 added, 1 removed.",
    );
    assert_eq!(notes(&report)[0], expected);
}

#[test]
fn a_problem_of_the_second_content_belongs_to_its_field() {
    for right in ["{\"a\":}", "no format", "<a>"] {
        let input = Input::new("compare")
            .with("source", "{}")
            .with("other", right);
        let problem = run(input).unwrap_err();
        assert_eq!(problem.field, Some("other"), "{right}");
    }
    let input = Input::new("compare")
        .with("source", "[1")
        .with("other", "[1]");
    assert_eq!(run(input).unwrap_err().field, Some("source"));
}

#[test]
fn a_repeated_key_has_a_sentence_with_its_side() {
    let report = compare("{\"a\":1}", "{\"a\":2,\"a\":1}");
    let notes = notes(&report);
    assert_eq!(notes[0].0, Tone::Caution);
    assert!(
        notes[0]
            .1
            .starts_with("On the right: The key a occurs again")
    );
}
