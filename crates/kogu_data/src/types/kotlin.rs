//! Classes of Kotlin for the library kotlinx.serialization.

use kogu_tool::Language;

use super::{
    Rules, four_digits, literal,
    model::{Declaration, Model, Type},
    names::{camel, property_names},
    push_all,
};
use crate::{output::Output, shape::Whole};

pub(super) static RULES: Rules = Rules {
    language: Language::Kotlin,
    reserved: &[
        "Any",
        "Boolean",
        "Double",
        "JsonElement",
        "JsonPrimitive",
        "List",
        "Long",
        "SerialName",
        "Serializable",
        "String",
        "ULong",
    ],
    has_unions: false,
    loss: None,
    write,
};

/// The keywords that are a name between backticks.
const QUOTED: &[&str] = &[
    "as",
    "break",
    "continue",
    "do",
    "else",
    "false",
    "for",
    "fun",
    "if",
    "in",
    "interface",
    "is",
    "null",
    "object",
    "package",
    "return",
    "super",
    "this",
    "throw",
    "true",
    "try",
    "typealias",
    "typeof",
    "val",
    "var",
    "when",
    "while",
];

/// The names that are not possible. The property `class` needs the method `getClass`, but each
/// object already has a final method with the name.
const FORBIDDEN: &[&str] = &["class"];

fn write(model: &Model, output: &mut Output) {
    let has_names = model.declarations.iter().any(|item| {
        let names = property_names(item.keys(), camel, FORBIDDEN);
        item.keys().zip(names).any(|(key, name)| key != name)
    });
    let imports = [
        (has_names, "SerialName"),
        (!model.declarations.is_empty(), "Serializable"),
        (model.has(|kind| *kind == Type::Any), "json.JsonElement"),
        (
            model.has(|kind| *kind == Type::Integer(Whole::Huge)),
            "json.JsonPrimitive",
        ),
    ];
    for (_, class) in imports.iter().filter(|(is_used, _)| *is_used) {
        output.push(&format!("import kotlinx.serialization.{class}\n"));
    }
    let has_imports = imports.iter().any(|(is_used, _)| *is_used);
    if model.needs_alias() {
        if has_imports {
            output.push("\n");
        }
        let kind = name(model, &model.root);
        output.push(&format!("typealias {} = {kind}\n", model.name));
    }
    let declarations = model.declarations.iter().map(|item| declare(model, item));
    push_all(output, declarations, has_imports || model.needs_alias());
}

fn declare(model: &Model, declaration: &Declaration) -> String {
    let title = &declaration.name;
    if declaration.properties.is_empty() {
        // A data class needs a property.
        return format!("@Serializable\nclass {title}\n");
    }
    let mut text = format!("@Serializable\ndata class {title}(\n");
    let names = property_names(declaration.keys(), camel, FORBIDDEN);
    for (property, field) in declaration.properties.iter().zip(names) {
        if field != property.key {
            let key = literal(&property.key, &['$'], four_digits);
            text += &format!("    @SerialName({key})\n");
        }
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
        let default = if property.is_optional { " = null" } else { "" };
        text += &format!("    val {quote}{field}{quote}: {kind}{default},\n");
    }
    text + ")\n"
}

fn name(model: &Model, kind: &Type) -> String {
    match kind {
        Type::Any | Type::Union(_) => "JsonElement".to_owned(),
        Type::Boolean => "Boolean".to_owned(),
        Type::Integer(Whole::Exact | Whole::Signed) => "Long".to_owned(),
        Type::Integer(Whole::Unsigned) => "ULong".to_owned(),
        // The class keeps the digits as a text.
        Type::Integer(Whole::Huge) => "JsonPrimitive".to_owned(),
        Type::Number => "Double".to_owned(),
        Type::Text => "String".to_owned(),
        Type::List(inner) => format!("List<{}>", name(model, inner)),
        Type::Object(position) => model.object_name(*position).to_owned(),
        Type::Nullable(inner) => format!("{}?", name(model, inner)),
    }
}
