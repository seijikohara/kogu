//! Structs of Rust with the attributes of Serde.

use kogu_tool::Language;

use super::{
    Rules,
    model::{Declaration, Model, Type},
    names::{property_names, snake},
    push_all,
};
use crate::{output::Output, shape::Whole};

pub(super) static RULES: Rules = Rules {
    language: Language::Rust,
    reserved: &[
        "Box",
        "Clone",
        "Debug",
        "Deserialize",
        "Err",
        "None",
        "Ok",
        "Option",
        "Result",
        "Self",
        "Serialize",
        "Some",
        "String",
        "Vec",
    ],
    has_unions: false,
    loss: None,
    write,
};

/// The keywords that `r#` turns into a name.
const RAW: &[&str] = &[
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "do", "dyn",
    "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl", "in", "let",
    "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub", "ref", "return",
    "static", "struct", "trait", "true", "try", "type", "typeof", "unsafe", "unsized", "use",
    "virtual", "where", "while", "yield",
];

/// The keywords that are never a name.
const FORBIDDEN: &[&str] = &["crate", "self", "super"];

fn write(model: &Model, output: &mut Output) {
    let has_objects = !model.declarations.is_empty();
    if has_objects {
        output.push("use serde::{Deserialize, Serialize};\n\n");
    }
    if model.needs_alias() {
        let kind = name(model, &model.root);
        output.push(&format!("pub type {} = {kind};\n", model.name));
    }
    let declarations = model.declarations.iter().map(|item| declare(model, item));
    push_all(output, declarations, model.needs_alias());
}

fn declare(model: &Model, declaration: &Declaration) -> String {
    let mut text = "#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]\n".to_owned();
    if declaration.properties.is_empty() {
        return text + &format!("pub struct {} {{}}\n", declaration.name);
    }
    text += &format!("pub struct {} {{\n", declaration.name);
    let names = property_names(declaration.keys(), snake, FORBIDDEN);
    for (property, field) in declaration.properties.iter().zip(names) {
        if field != property.key {
            // The debug form of a text is a literal of Rust.
            text += &format!("    #[serde(rename = {:?})]\n", property.key);
        }
        let raw = if RAW.contains(&field.as_str()) {
            "r#"
        } else {
            ""
        };
        let (inner, is_nullable) = property.kind.without_null();
        let mut kind = name(model, inner);
        if property.is_optional || is_nullable {
            kind = format!("Option<{kind}>");
        }
        if property.is_optional {
            text += "    #[serde(default, skip_serializing_if = \"Option::is_none\")]\n";
        }
        text += &format!("    pub {raw}{field}: {kind},\n");
    }
    text + "}\n"
}

fn name(model: &Model, kind: &Type) -> String {
    match kind {
        Type::Any | Type::Union(_) => "serde_json::Value".to_owned(),
        Type::Boolean => "bool".to_owned(),
        Type::Integer(Whole::Exact | Whole::Signed) => "i64".to_owned(),
        Type::Integer(Whole::Unsigned) => "u64".to_owned(),
        // The feature `arbitrary_precision` of the library keeps all digits.
        Type::Integer(Whole::Huge) => "serde_json::Number".to_owned(),
        Type::Number => "f64".to_owned(),
        Type::Text => "String".to_owned(),
        Type::List(inner) => format!("Vec<{}>", name(model, inner)),
        Type::Object(position) => model.object_name(*position).to_owned(),
        Type::Nullable(inner) => format!("Option<{}>", name(model, inner)),
    }
}
