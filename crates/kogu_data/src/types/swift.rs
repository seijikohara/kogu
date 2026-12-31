//! Structs of Swift that a `JSONDecoder` can create.

use kogu_tool::Language;

use super::{
    Rules, braces, literal,
    model::{Declaration, Model, Type},
    names::{camel, property_names},
    push_all,
};
use crate::{output::Output, shape::Whole};

pub(super) static RULES: Rules = Rules {
    language: Language::Swift,
    reserved: &[
        "Any",
        "Array",
        "Bool",
        "Codable",
        "CodingKey",
        "CodingKeys",
        "Decimal",
        "Decodable",
        "Decoder",
        "Dictionary",
        "Double",
        "Encodable",
        "Encoder",
        "Int64",
        "JSONValue",
        "Optional",
        "Protocol",
        "Self",
        "String",
        "Type",
        "UInt64",
    ],
    has_unions: false,
    loss: Some((
        Whole::Huge,
        "Decimal of Swift keeps only the first 38 digits of a number.",
    )),
    write,
};

/// The keywords that are a name between backticks.
const QUOTED: &[&str] = &[
    "as",
    "associatedtype",
    "break",
    "case",
    "catch",
    "class",
    "continue",
    "default",
    "defer",
    "deinit",
    "do",
    "else",
    "enum",
    "extension",
    "fallthrough",
    "false",
    "fileprivate",
    "for",
    "func",
    "guard",
    "if",
    "import",
    "in",
    "inout",
    "internal",
    "is",
    "let",
    "nil",
    "operator",
    "precedencegroup",
    "private",
    "protocol",
    "public",
    "repeat",
    "rethrows",
    "return",
    "static",
    "struct",
    "subscript",
    "super",
    "switch",
    "throw",
    "throws",
    "true",
    "try",
    "typealias",
    "var",
    "where",
    "while",
];

/// The names with another meaning after a point.
const FORBIDDEN: &[&str] = &["init", "self"];

/// A type for each value of JSON. Swift has no such type.
const JSON_VALUE: &str = "enum JSONValue: Codable {
    case null
    case bool(Bool)
    case number(Decimal)
    case string(String)
    case array([JSONValue])
    case object([String: JSONValue])

    init(from decoder: Decoder) throws {
        let container = try decoder.singleValueContainer()
        if container.decodeNil() {
            self = .null
        } else if let value = try? container.decode(Bool.self) {
            self = .bool(value)
        } else if let value = try? container.decode(Decimal.self) {
            self = .number(value)
        } else if let value = try? container.decode(String.self) {
            self = .string(value)
        } else if let value = try? container.decode([JSONValue].self) {
            self = .array(value)
        } else {
            self = .object(try container.decode([String: JSONValue].self))
        }
    }

    func encode(to encoder: Encoder) throws {
        var container = encoder.singleValueContainer()
        switch self {
        case .null: try container.encodeNil()
        case .bool(let value): try container.encode(value)
        case .number(let value): try container.encode(value)
        case .string(let value): try container.encode(value)
        case .array(let value): try container.encode(value)
        case .object(let value): try container.encode(value)
        }
    }
}
";

fn write(model: &Model, output: &mut Output) {
    let has_any = model.has(|kind| *kind == Type::Any);
    let has_foundation = has_any || model.has(|kind| *kind == Type::Integer(Whole::Huge));
    if has_foundation {
        output.push("import Foundation\n");
    }
    if model.needs_alias() {
        if has_foundation {
            output.push("\n");
        }
        let kind = name(model, &model.root);
        output.push(&format!("typealias {} = {kind}\n", model.name));
    }
    let declarations = model.declarations.iter().map(|item| declare(model, item));
    let extra = has_any.then(|| JSON_VALUE.to_owned());
    let needs_space = has_foundation || model.needs_alias();
    push_all(output, declarations.chain(extra), needs_space);
}

fn declare(model: &Model, declaration: &Declaration) -> String {
    let title = &declaration.name;
    if declaration.properties.is_empty() {
        return format!("struct {title}: Codable {{}}\n");
    }
    let names = property_names(declaration.keys(), camel, FORBIDDEN);
    let mut text = format!("struct {title}: Codable {{\n");
    let mut cases = String::new();
    for (property, field) in declaration.properties.iter().zip(&names) {
        let quote = if QUOTED.contains(&field.as_str()) {
            "`"
        } else {
            ""
        };
        let (inner, is_nullable) = property.kind.without_null();
        let mut kind = name(model, inner);
        if property.is_optional || is_nullable {
            kind.push('?');
        }
        text += &format!("    let {quote}{field}{quote}: {kind}\n");
        cases += &format!("        case {quote}{field}{quote}");
        if *field != property.key {
            cases += &format!(" = {}", literal(&property.key, &[], braces));
        }
        cases.push('\n');
    }
    if declaration
        .keys()
        .zip(&names)
        .any(|(key, name)| key != name)
    {
        text += &format!("\n    enum CodingKeys: String, CodingKey {{\n{cases}    }}\n");
    }
    text + "}\n"
}

fn name(model: &Model, kind: &Type) -> String {
    match kind {
        Type::Any | Type::Union(_) => "JSONValue".to_owned(),
        Type::Boolean => "Bool".to_owned(),
        Type::Integer(Whole::Exact | Whole::Signed) => "Int64".to_owned(),
        Type::Integer(Whole::Unsigned) => "UInt64".to_owned(),
        Type::Integer(Whole::Huge) => "Decimal".to_owned(),
        Type::Number => "Double".to_owned(),
        Type::Text => "String".to_owned(),
        Type::List(inner) => format!("[{}]", name(model, inner)),
        Type::Object(position) => model.object_name(*position).to_owned(),
        Type::Nullable(inner) => format!("{}?", name(model, inner)),
    }
}
