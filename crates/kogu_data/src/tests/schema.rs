//! Tests for the mode Schema.

use kogu_tool::{Input, Part, Problem, Report, Tone};

use super::{notes, run};

fn create(source: &str) -> Report {
    run(Input::new("schema").with("source", source)).unwrap()
}

fn check(source: &str, schema: &str) -> Result<Report, Problem> {
    run(Input::new("schema")
        .with("source", source)
        .with_choice("task", "check")
        .with("schema", schema))
}

#[test]
fn each_format_matches_its_own_schema() {
    for source in [
        r#"{"a":[1,{"b":null}],"at":"2026-12-31T00:00:00Z"}"#,
        "a: [1, x]\nday: 2026-12-31\nmail: aiko@example.com\n",
        "a = 1.5\nat = 1979-05-27T07:32:00Z\nlocal = 07:32:00\n",
        "<a><b id='1'>x</b><b>y</b><c/></a>",
    ] {
        let schema = create(source).first_text().to_owned();
        assert!(schema.contains("\"required\""), "{schema}");
        let report = check(source, &schema).unwrap();
        assert_eq!(
            notes(&report)[0],
            (Tone::Good, "The content matches the schema."),
            "{source}\n{schema}"
        );
    }
}

#[test]
fn the_documents_of_yaml_are_examples() {
    let report = create("a: 1\nb: 1\n---\na: 1.5\n");
    let expected = "{
  \"$schema\": \"https://json-schema.org/draft/2020-12/schema\",
  \"type\": \"object\",
  \"properties\": {
    \"a\": {
      \"type\": \"number\"
    },
    \"b\": {
      \"type\": \"integer\"
    }
  },
  \"required\": [
    \"a\"
  ]
}";
    assert_eq!(report.first_text(), expected);
}

#[test]
fn a_table_shows_the_violations() {
    let schema = "type: object\nproperties:\n  a: {type: string}\nrequired: [a, b]\n";
    let report = check("{\n\"a\": 1.10}", schema).unwrap();
    assert_eq!(
        notes(&report),
        [(Tone::Bad, "The content has 2 violations of the schema.")]
    );
    let Some(Part::Table(table)) = report.parts.get(1) else {
        panic!("the report has no table");
    };
    let rows: Vec<Vec<_>> = table
        .rows
        .iter()
        .map(|row| row.iter().map(|cell| cell.text.as_str()).collect())
        .collect();
    assert!(rows.contains(&vec![
        "$.a",
        "2",
        "1.10",
        "The value is not of type \"string\""
    ]));
    assert!(rows.contains(&vec![
        "$",
        "1",
        "{\"a\":1.10}",
        "\"b\" is a required property"
    ]));
}

#[test]
fn a_problem_of_the_schema_belongs_to_its_field() {
    for schema in [
        "{\"type\":",
        "{\"type\":\"x\"}",
        "<a/>",
        "a = 1",
        "[1]",
        "x",
    ] {
        let problem = check("[1]", schema).unwrap_err();
        assert_eq!(problem.field, Some("schema"), "{schema}");
    }
    let problem = check("[1", "{}").unwrap_err();
    assert_eq!(problem.field, Some("source"));
}
