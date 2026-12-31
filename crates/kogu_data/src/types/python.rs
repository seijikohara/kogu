//! Typed dictionaries of Python 3.11 or later.

use kogu_tool::Language;

use super::{
    Rules, four_digits, literal,
    model::{Declaration, Model, Type},
    push_all,
};
use crate::output::Output;

pub(super) static RULES: Rules = Rules {
    language: Language::Python,
    reserved: &["Any", "False", "None", "NotRequired", "True", "TypedDict"],
    has_unions: true,
    loss: None,
    write,
};

const KEYWORDS: &[&str] = &[
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue",
    "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import",
    "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while",
    "with", "yield",
];

fn write(model: &Model, output: &mut Output) {
    let mut properties = model.declarations.iter().flat_map(|item| &item.properties);
    let has_optional = properties.any(|property| property.is_optional);
    let imports = [
        (model.has(|kind| *kind == Type::Any), "Any"),
        (has_optional, "NotRequired"),
        (!model.declarations.is_empty(), "TypedDict"),
    ];
    let imports: Vec<_> = imports
        .into_iter()
        .filter_map(|(is_used, name)| is_used.then_some(name))
        .collect();
    if !imports.is_empty() {
        output.push(&format!("from typing import {}\n\n", imports.join(", ")));
    }
    // The first statement about a type must come after the types that it uses.
    let positions = model.used_first.iter();
    let declarations = positions.filter_map(|position| model.declarations.get(*position));
    // The usual style has two empty lines between classes.
    let declarations = declarations.map(|item| declare(model, item) + "\n");
    push_all(output, declarations, !imports.is_empty());
    if model.needs_alias() {
        if !model.declarations.is_empty() {
            output.push("\n");
        }
        let kind = name(model, &model.root);
        output.push(&format!("{} = {kind}\n", model.name));
    } else {
        // The last class needs no empty line after it.
        output.text.truncate(output.text.trim_end().len());
        output.push("\n");
    }
}

fn declare(model: &Model, declaration: &Declaration) -> String {
    let title = &declaration.name;
    let kind = |property: &super::model::Property| {
        let kind = name(model, &property.kind);
        if property.is_optional {
            format!("NotRequired[{kind}]")
        } else {
            kind
        }
    };
    if declaration.keys().all(is_name) {
        let mut text = format!("class {title}(TypedDict):\n");
        for property in &declaration.properties {
            text += &format!("    {}: {}\n", property.key, kind(property));
        }
        if declaration.properties.is_empty() {
            text += "    pass\n";
        }
        return text;
    }
    let mut text = format!("{title} = TypedDict(\n    \"{title}\",\n    {{\n");
    for property in &declaration.properties {
        let key = literal(&property.key, &[], four_digits);
        text += &format!("        {key}: {},\n", kind(property));
    }
    text + "    },\n)\n"
}

/// Returns whether a class can have the key as a name. Python changes a name that starts with
/// two underscores, and some names with other letters than those of ASCII.
fn is_name(key: &str) -> bool {
    key.starts_with(|c: char| c == '_' || c.is_ascii_alphabetic())
        && key.chars().all(|c| c == '_' || c.is_ascii_alphanumeric())
        && !key.starts_with("__")
        && !KEYWORDS.contains(&key)
}

fn name(model: &Model, kind: &Type) -> String {
    match kind {
        Type::Any => "Any".to_owned(),
        Type::Boolean => "bool".to_owned(),
        Type::Integer(_) => "int".to_owned(),
        Type::Number => "float".to_owned(),
        Type::Text => "str".to_owned(),
        Type::List(inner) => format!("list[{}]", name(model, inner)),
        Type::Object(position) => model.object_name(*position).to_owned(),
        Type::Union(types) => {
            let types: Vec<_> = types.iter().map(|kind| name(model, kind)).collect();
            types.join(" | ")
        }
        Type::Nullable(inner) => format!("{} | None", name(model, inner)),
    }
}
