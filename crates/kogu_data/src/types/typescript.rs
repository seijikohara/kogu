//! Interfaces of TypeScript.

use kogu_tool::Language;

use super::{
    Rules, four_digits, literal,
    model::{Declaration, Model, Type},
    push_all,
};
use crate::{output::Output, shape::Whole};

pub(super) static RULES: Rules = Rules {
    language: Language::TypeScript,
    reserved: &[
        "Any",
        "Array",
        "BigInt",
        "Boolean",
        "Date",
        "Error",
        "Function",
        "Map",
        "Never",
        "Null",
        "Number",
        "Object",
        "Promise",
        "Record",
        "Set",
        "String",
        "Symbol",
        "Undefined",
        "Unknown",
        "Void",
    ],
    has_unions: true,
    loss: Some((
        Whole::Signed,
        "JSON.parse of JavaScript changes the digits of the largest whole numbers.",
    )),
    write,
};

fn write(model: &Model, output: &mut Output) {
    if model.needs_alias() {
        output.push(&format!(
            "export type {} = {};\n",
            model.name,
            name(model, &model.root)
        ));
    }
    let declarations = model.declarations.iter().map(|item| declare(model, item));
    push_all(output, declarations, model.needs_alias());
}

fn declare(model: &Model, declaration: &Declaration) -> String {
    let mut text = format!("export interface {} {{\n", declaration.name);
    for property in &declaration.properties {
        let sign = if property.is_optional { "?" } else { "" };
        let kind = name(model, &property.kind);
        text += &format!("  {}{sign}: {kind};\n", key(&property.key));
    }
    text + "}\n"
}

/// Returns a key as the name of a property. Reserved words are valid names there.
fn key(key: &str) -> String {
    let is_start = |c: char| c == '_' || c == '$' || unicode_ident::is_xid_start(c);
    let is_name = key.starts_with(is_start)
        && key
            .chars()
            .all(|c| c == '$' || unicode_ident::is_xid_continue(c));
    if is_name {
        key.to_owned()
    } else {
        literal(key, &[], four_digits)
    }
}

fn name(model: &Model, kind: &Type) -> String {
    match kind {
        Type::Any => "unknown".to_owned(),
        Type::Boolean => "boolean".to_owned(),
        Type::Integer(_) | Type::Number => "number".to_owned(),
        Type::Text => "string".to_owned(),
        Type::List(inner) => match **inner {
            Type::Nullable(_) | Type::Union(_) => format!("({})[]", name(model, inner)),
            _ => format!("{}[]", name(model, inner)),
        },
        Type::Object(position) => model.object_name(*position).to_owned(),
        Type::Union(types) => {
            let types: Vec<_> = types.iter().map(|kind| name(model, kind)).collect();
            types.join(" | ")
        }
        Type::Nullable(inner) => format!("{} | null", name(model, inner)),
    }
}
