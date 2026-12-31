//! Classes of C# for the library System.Text.Json.

use kogu_tool::Language;

use super::{
    Rules, alias_comment, four_digits, literal,
    model::{Declaration, Model, Type},
    names::{pascal, property_names},
    push_all,
};
use crate::{output::Output, shape::Whole};

pub(super) static RULES: Rules = Rules {
    language: Language::CSharp,
    reserved: &[
        "JsonElement",
        "JsonPropertyName",
        "JsonPropertyNameAttribute",
        "List",
        "Object",
        "String",
        "System",
    ],
    has_unions: false,
    loss: None,
    write,
};

/// The members that each object already has.
const MEMBERS: &[&str] = &[
    "Equals",
    "Finalize",
    "GetHashCode",
    "GetType",
    "MemberwiseClone",
    "ReferenceEquals",
    "ToString",
];

fn write(model: &Model, output: &mut Output) {
    output.push("#nullable enable\n\n");
    let has_properties = model
        .declarations
        .iter()
        .any(|item| item.keys().next().is_some());
    let has_elements = model.has(|kind| matches!(kind, Type::Any | Type::Integer(Whole::Huge)));
    let has_lists = model.has(|kind| matches!(kind, Type::List(_)));
    for (is_used, namespace) in [
        (has_lists, "System.Collections.Generic"),
        (has_elements, "System.Text.Json"),
        (has_properties, "System.Text.Json.Serialization"),
    ] {
        if is_used {
            output.push(&format!("using {namespace};\n"));
        }
    }
    let has_imports = has_properties || has_elements || has_lists;
    if model.needs_alias() {
        if has_imports {
            output.push("\n");
        }
        output.push(&alias_comment(model, &name(model, &model.root)));
    }
    let declarations = model.declarations.iter().map(|item| declare(model, item));
    push_all(output, declarations, has_imports || model.needs_alias());
}

fn declare(model: &Model, declaration: &Declaration) -> String {
    let title = &declaration.name;
    // A member cannot have the name of its class.
    let mut forbidden = MEMBERS.to_vec();
    forbidden.push(title);
    let names = property_names(declaration.keys(), pascal, &forbidden);
    let properties = declaration.properties.iter().zip(names);
    let properties = properties.map(|(property, member)| {
        let key = literal(&property.key, &[], four_digits);
        let (inner, is_nullable) = property.kind.without_null();
        let mut kind = name(model, inner);
        if property.is_optional || is_nullable {
            kind.push('?');
        }
        let required = if property.is_optional {
            ""
        } else {
            "required "
        };
        format!(
            "    [JsonPropertyName({key})]\n    public {required}{kind} {member} {{ get; init; }}\n"
        )
    });
    let properties: Vec<_> = properties.collect();
    let properties = properties.join("\n");
    format!("public sealed class {title}\n{{\n{properties}}}\n")
}

fn name(model: &Model, kind: &Type) -> String {
    match kind {
        // The class keeps the digits of a huge number.
        Type::Any | Type::Union(_) | Type::Integer(Whole::Huge) => "JsonElement".to_owned(),
        Type::Boolean => "bool".to_owned(),
        Type::Integer(Whole::Exact | Whole::Signed) => "long".to_owned(),
        Type::Integer(Whole::Unsigned) => "ulong".to_owned(),
        Type::Number => "double".to_owned(),
        Type::Text => "string".to_owned(),
        Type::List(inner) => format!("List<{}>", name(model, inner)),
        Type::Object(position) => model.object_name(*position).to_owned(),
        Type::Nullable(inner) => format!("{}?", name(model, inner)),
    }
}
