//! Tests for the mode Types.
//!
//! The compilers of Rust, Go, Java, and Swift, and the interpreters of Python and Node accept
//! the expected texts. The other languages follow the documentation of their libraries.

use kogu_tool::{Input, Language, Part, Report, Tone};

use super::{notes, run};
use crate::types::LANGUAGES;

/// A value with a reserved word, an invalid name, null, and an optional key.
const SOURCE: &str = r#"{"type":"a","first-name":null,"items":[{"id":1,"名前":"x"},
    {"id":18446744073709551615,"名前":null,"class":[1,2.5]}]}"#;

fn create(source: &str, language: &'static str, name: &str) -> Report {
    let input = Input::new("types")
        .with("source", source)
        .with_choice("language", language)
        .with("name", name);
    run(input).unwrap()
}

fn code(source: &str, language: &'static str) -> String {
    create(source, language, "").first_text().to_owned()
}

#[test]
fn each_choice_has_its_own_language() {
    let expected = [
        Language::TypeScript,
        Language::Rust,
        Language::Go,
        Language::Java,
        Language::Kotlin,
        Language::CSharp,
        Language::Swift,
        Language::Python,
        Language::Php,
    ];
    let languages: Vec<_> = LANGUAGES
        .iter()
        .flat_map(|choice| create("{}", choice.id, "").parts)
        .filter_map(|part| match part {
            Part::Text(text) => Some(text.language),
            _ => None,
        })
        .collect();
    assert_eq!(languages, expected);
}

#[test]
fn typescript_has_interfaces() {
    let expected = r#"export interface Root {
  type: string;
  "first-name": unknown;
  items: Item[];
}

export interface Item {
  id: number;
  名前: string | null;
  class?: number[];
}
"#;
    assert_eq!(code(SOURCE, "typescript"), expected);
}

#[test]
fn rust_has_structs() {
    let expected = r#"use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Root {
    pub r#type: String,
    #[serde(rename = "first-name")]
    pub first_name: serde_json::Value,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: u64,
    pub 名前: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<Vec<f64>>,
}
"#;
    assert_eq!(code(SOURCE, "rust"), expected);
}

#[test]
fn go_has_structs_with_tags() {
    // The columns are from the command `gofmt`.
    let expected = "package types

type Root struct {
\tType      string `json:\"type\"`
\tFirstName any    `json:\"first-name\"`
\tItems     []Item `json:\"items\"`
}

type Item struct {
\tID    uint64    `json:\"id\"`
\tX名前   *string   `json:\"名前\"`
\tClass []float64 `json:\"class,omitempty\"`
}
";
    assert_eq!(code(SOURCE, "go"), expected);
    let source = r#"{"-":1,"a,b":2}"#;
    let expected = "package types

// A tag cannot have the key \"a,b\", so AB needs own code.
type Root struct {
\tValue int64 `json:\"-,\"`
\tAB    int64 `json:\"-\"`
}
";
    assert_eq!(code(source, "go"), expected);
}

#[test]
fn java_has_records() {
    let expected = r#"import com.fasterxml.jackson.annotation.JsonProperty;
import java.math.BigInteger;
import java.util.List;

record Root(
    String type,
    @JsonProperty("first-name") Object firstName,
    List<Item> items
) {}

record Item(
    BigInteger id,
    String 名前,
    @JsonProperty("class") List<Double> class_
) {}
"#;
    assert_eq!(code(SOURCE, "java"), expected);
    // Only an optional number needs a class.
    let source = r#"[{"a":1,"b":true},{"b":false}]"#;
    let expected = "import java.util.List;

// Root is List<RootItem>.

record RootItem(
    Long a,
    boolean b
) {}
";
    assert_eq!(code(source, "java"), expected);
}

#[test]
fn kotlin_has_data_classes() {
    let expected = r#"import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonElement

@Serializable
data class Root(
    val type: String,
    @SerialName("first-name")
    val firstName: JsonElement,
    val items: List<Item>,
)

@Serializable
data class Item(
    val id: ULong,
    val 名前: String?,
    @SerialName("class")
    val class_: List<Double>? = null,
)
"#;
    assert_eq!(code(SOURCE, "kotlin"), expected);
    let text = code(r#"{"$a":1,"in":2}"#, "kotlin");
    assert!(text.contains(r#"@SerialName("\$a")"#), "{text}");
    assert!(text.contains("val `in`: Long,"), "{text}");
}

#[test]
fn csharp_has_classes() {
    let expected = r#"#nullable enable

using System.Collections.Generic;
using System.Text.Json;
using System.Text.Json.Serialization;

public sealed class Root
{
    [JsonPropertyName("type")]
    public required string Type { get; init; }

    [JsonPropertyName("first-name")]
    public required JsonElement FirstName { get; init; }

    [JsonPropertyName("items")]
    public required List<Item> Items { get; init; }
}

public sealed class Item
{
    [JsonPropertyName("id")]
    public required ulong Id { get; init; }

    [JsonPropertyName("名前")]
    public required string? 名前 { get; init; }

    [JsonPropertyName("class")]
    public List<double>? Class { get; init; }
}
"#;
    assert_eq!(code(SOURCE, "csharp"), expected);
    // A property cannot have the name of its class.
    let text = code(r#"{"root":1}"#, "csharp");
    assert!(text.contains("long Root_ {"), "{text}");
}

#[test]
fn swift_has_structs() {
    let text = code(SOURCE, "swift");
    let expected = r#"import Foundation

struct Root: Codable {
    let type: String
    let firstName: JSONValue
    let items: [Item]

    enum CodingKeys: String, CodingKey {
        case type
        case firstName = "first-name"
        case items
    }
}

struct Item: Codable {
    let id: UInt64
    let 名前: String?
    let `class`: [Double]?
}

enum JSONValue: Codable {
"#;
    assert!(text.starts_with(expected), "{text}");
}

#[test]
fn python_has_typed_dictionaries() {
    let expected = r#"from typing import Any, NotRequired, TypedDict


Item = TypedDict(
    "Item",
    {
        "id": int,
        "名前": str | None,
        "class": NotRequired[list[float]],
    },
)


Root = TypedDict(
    "Root",
    {
        "type": str,
        "first-name": Any,
        "items": list[Item],
    },
)
"#;
    assert_eq!(code(SOURCE, "python"), expected);
    let source = r#"[{"a":1,"b":{}},{"a":"x","b":{}}]"#;
    let expected = "from typing import TypedDict


class B(TypedDict):
    pass


class RootItem(TypedDict):
    a: int | str
    b: B


Root = list[RootItem]
";
    assert_eq!(code(source, "python"), expected);
}

#[test]
fn php_has_classes() {
    let expected = r"<?php

declare(strict_types=1);

use Symfony\Component\Serializer\Attribute\SerializedName;

final readonly class Root
{
    /**
     * @param list<Item> $items
     */
    public function __construct(
        public string $type,
        #[SerializedName('first-name')]
        public mixed $firstName,
        public array $items,
    ) {
    }
}

final readonly class Item
{
    /**
     * @param list<float> $class
     */
    public function __construct(
        public int|float $id,
        public ?string $名前,
        public ?array $class = null,
    ) {
    }
}
";
    assert_eq!(code(SOURCE, "php"), expected);
    // An optional parameter must be the last one, and a class cannot have the name `List`.
    let source = r#"[{"a":1,"b":1,"list":{}},{"b":"x","list":{}}]"#;
    let text = code(source, "php");
    let expected = "        public int|string $b,
        public ListValue $list,
        public ?int $a = null,
";
    assert!(text.contains(expected), "{text}");
}

#[test]
fn a_type_without_an_object_has_the_name() {
    for (language, expected) in [
        ("typescript", "export type Root = (number | null)[];\n"),
        ("rust", "pub type Root = Vec<Option<i64>>;\n"),
        ("go", "package types\n\ntype Root []*int64\n"),
        ("java", "import java.util.List;\n\n// Root is List<Long>.\n"),
        ("kotlin", "typealias Root = List<Long?>\n"),
        ("swift", "typealias Root = [Int64?]\n"),
        ("python", "Root = list[int | None]\n"),
    ] {
        assert_eq!(code("[1,null]", language), expected);
    }
}

#[test]
fn equal_objects_share_a_type() {
    let source = r#"{"a":{"user":{"id":1}},"b":{"user":{"id":9007199254740993}},
        "c":{"user":{"id":"x"}}}"#;
    let text = code(source, "rust");
    let names: Vec<_> = text
        .lines()
        .filter_map(|line| line.strip_prefix("pub struct "))
        .collect();
    assert_eq!(names, ["Root {", "A {", "User {", "B {", "C {", "User2 {"]);
}

#[test]
fn the_name_of_the_user_becomes_valid() {
    for (name, expected) in [
        ("Order", "export interface Order {"),
        (" my order ", "export interface MyOrder {"),
        ("string", "export interface StringValue {"),
        ("2", "export interface T2 {"),
        ("}", "export interface Value {"),
    ] {
        let report = create("{}", "typescript", name);
        assert!(report.first_text().starts_with(expected), "{name}");
    }
}

#[test]
fn a_caution_tells_about_lost_digits() {
    for (source, language, count) in [
        ("9007199254740992", "typescript", 0),
        ("[{\"a\":9007199254740993}]", "typescript", 1),
        ("9223372036854775807", "php", 0),
        ("9223372036854775808", "php", 1),
        ("18446744073709551615", "swift", 0),
        ("18446744073709551616", "swift", 1),
        ("18446744073709551616", "rust", 0),
    ] {
        let report = create(source, language, "");
        let cautions = notes(&report);
        let cautions = cautions.iter().filter(|(tone, _)| *tone == Tone::Caution);
        assert_eq!(cautions.count(), count, "{source} {language}");
    }
}

#[test]
fn all_formats_have_types() {
    let expected = "export interface Root {\n  a: number;\n  b?: string;\n}\n";
    assert_eq!(code("a: 1\n---\na: 2\nb: x\n", "typescript"), expected);
    let expected = "export interface Root {\n  a: string;\n}\n";
    assert_eq!(code("a = 2026-12-31\n", "typescript"), expected);
    let report = create("<a><b>1</b><b>2</b></a>", "typescript", "");
    assert!(report.first_text().contains("b: string[];"));
    assert!(!notes(&report).is_empty());
}

#[test]
fn a_value_with_too_many_types_is_a_problem() {
    let entries: Vec<_> = (0..10_000).map(|i| format!("\"k{i}\":{{}}")).collect();
    let source = format!("{{{}}}", entries.join(","));
    let problem = run(Input::new("types").with("source", source)).unwrap_err();
    assert_eq!(problem.message, "The content needs more than 10,000 types.");
}
