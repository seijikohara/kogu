//! Tests for the mode Query.

use kogu_tool::{Input, Part, Report, Tone, Tool, testing};

use super::{notes, run};
use crate::tool::StructuredData;

const JSON: &str = "{\"items\":[\n{\"id\":12345678901234567890,\"price\":1.10},\n{\"id\":2}]}";
const XML: &str = "<shop>\n<item id='1'>Tea</item>\n<item id='2'>Cup</item>\n</shop>";

fn input(source: &str, query: &str) -> Input {
    Input::new("query")
        .with("source", source)
        .with("query", query)
}

fn rows(report: &Report) -> Vec<Vec<&str>> {
    let table = report.parts.iter().find_map(|part| match part {
        Part::Table(table) => Some(table),
        _ => None,
    });
    let rows = table.into_iter().flat_map(|table| &table.rows);
    rows.map(|row| row.iter().map(|cell| cell.text.as_str()).collect())
        .collect()
}

#[test]
fn a_json_path_returns_the_values_and_their_places() {
    let report = run(input(JSON, "$.items[*].id")).unwrap();
    assert_eq!(report.first_text(), "[\n  12345678901234567890,\n  2\n]");
    let expected = [
        ["$.items[0].id", "2", "12345678901234567890"],
        ["$.items[1].id", "3", "2"],
    ];
    assert_eq!(rows(&report), expected);
    let report = run(input(JSON, "$.items[0].price")).unwrap();
    assert_eq!(report.first_text(), "1.10");
    let report = run(input(JSON, "$.missing")).unwrap();
    assert_eq!(
        notes(&report),
        [(Tone::Plain, "No value matches the query.")]
    );
}

#[test]
fn all_formats_except_xml_have_two_languages() {
    for source in [
        JSON,
        "items:\n  - id: 1.10\n  - id: 2",
        "[[items]]\nid = 1.10\n[[items]]\nid = 2",
    ] {
        let input = input(source, ".items[-1].id").with_choice("query_language", "jq");
        assert_eq!(run(input).unwrap().first_text(), "2");
    }
}

#[test]
fn xml_uses_xpath() {
    let input = |query| input(XML, query).with_choice("query_language", "jq");
    let report = run(input("//item/@id")).unwrap();
    assert_eq!(report.first_text(), "1\n2");
    let expected = [
        ["/shop/item[1]/@id", "2", "1"],
        ["/shop/item[2]/@id", "3", "2"],
    ];
    assert_eq!(rows(&report), expected);
    assert_eq!(run(input("count(//item)")).unwrap().first_text(), "2");
    let ids = |input: &Input| -> Vec<_> {
        let fields = StructuredData.fields(input);
        fields.iter().map(|field| field.id).collect()
    };
    assert_eq!(ids(&input("")), ["source", "format", "query"]);
    let json = testing::complete(&StructuredData, Input::new("query").with("source", "{}"));
    assert_eq!(ids(&json), ["source", "format", "query_language", "query"]);
}

#[test]
fn a_problem_belongs_to_its_field() {
    for (source, query, field) in [
        ("{", "$", "source"),
        ("{}", "$[", "query"),
        ("<a", "/", "source"),
        ("<a/>", "/[", "query"),
    ] {
        let problem = run(input(source, query)).unwrap_err();
        assert_eq!(problem.field, Some(field), "{source} {query}");
        assert!(problem.place.is_some(), "{source} {query}");
    }
    let long = "$".repeat(10_001);
    let problem = run(input("{}", &long)).unwrap_err();
    assert_eq!(problem.field, Some("query"));
}
