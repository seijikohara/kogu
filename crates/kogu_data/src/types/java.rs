//! Records of Java with the annotations of Jackson.

use kogu_tool::Language;

use super::{
    Rules, alias_comment, four_digits, literal,
    model::{Declaration, Model, Type},
    names::{camel, property_names},
    push_all,
};
use crate::{output::Output, shape::Whole};

pub(super) static RULES: Rules = Rules {
    language: Language::Java,
    reserved: &[
        "BigInteger",
        "Boolean",
        "Double",
        "JsonProperty",
        "List",
        "Long",
        "Object",
        "Record",
        "String",
    ],
    has_unions: false,
    loss: None,
    write,
};

/// The keywords, and the methods of an object that a component cannot replace.
const FORBIDDEN: &[&str] = &[
    "abstract",
    "assert",
    "boolean",
    "break",
    "byte",
    "case",
    "catch",
    "char",
    "class",
    "clone",
    "const",
    "continue",
    "default",
    "do",
    "double",
    "else",
    "enum",
    "extends",
    "false",
    "final",
    "finalize",
    "finally",
    "float",
    "for",
    "getClass",
    "goto",
    "hashCode",
    "if",
    "implements",
    "import",
    "instanceof",
    "int",
    "interface",
    "long",
    "native",
    "new",
    "notify",
    "notifyAll",
    "null",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "short",
    "static",
    "strictfp",
    "super",
    "switch",
    "synchronized",
    "this",
    "throw",
    "throws",
    "toString",
    "transient",
    "true",
    "try",
    "void",
    "volatile",
    "wait",
    "while",
];

fn write(model: &Model, output: &mut Output) {
    let has_names = model.declarations.iter().any(|item| {
        let names = property_names(item.keys(), camel, FORBIDDEN);
        item.keys().zip(names).any(|(key, name)| key != name)
    });
    let has_lists = model.has(|kind| matches!(kind, Type::List(_)));
    let has_large = model.has(is_large);
    for (is_used, class) in [
        (has_names, "com.fasterxml.jackson.annotation.JsonProperty"),
        (has_large, "java.math.BigInteger"),
        (has_lists, "java.util.List"),
    ] {
        if is_used {
            output.push(&format!("import {class};\n"));
        }
    }
    let has_imports = has_names || has_lists || has_large;
    if model.needs_alias() {
        if has_imports {
            output.push("\n");
        }
        output.push(&alias_comment(model, &name(model, &model.root)));
    }
    let declarations = model.declarations.iter().map(|item| declare(model, item));
    push_all(output, declarations, has_imports || model.needs_alias());
}

const fn is_large(kind: &Type) -> bool {
    matches!(kind, Type::Integer(Whole::Unsigned | Whole::Huge))
}

fn declare(model: &Model, declaration: &Declaration) -> String {
    let names = property_names(declaration.keys(), camel, FORBIDDEN);
    let components = declaration.properties.iter().zip(names);
    let components = components.map(|(property, component)| {
        let annotation = if component == property.key {
            String::new()
        } else {
            format!("@JsonProperty({}) ", literal(&property.key, &[], escape))
        };
        // Only a class can be null, so a primitive type is for a value that is always there.
        let kind = match &property.kind {
            Type::Boolean if !property.is_optional => "boolean".to_owned(),
            Type::Number if !property.is_optional => "double".to_owned(),
            Type::Integer(_) if !property.is_optional && !is_large(&property.kind) => {
                "long".to_owned()
            }
            kind => name(model, kind),
        };
        format!("\n    {annotation}{kind} {component}")
    });
    let components: Vec<_> = components.collect();
    let end = if components.is_empty() { "" } else { "\n" };
    let components = components.join(",");
    format!("record {}({components}{end}) {{}}\n", declaration.name)
}

/// Returns an escape sequence. Java replaces a sequence such as `\u000a` before it reads the
/// text, so a control character needs the octal form.
fn escape(character: char) -> String {
    let code = u32::from(character);
    if code <= 0xff {
        format!("\\{code:03o}")
    } else {
        four_digits(character)
    }
}

fn name(model: &Model, kind: &Type) -> String {
    match kind {
        Type::Any | Type::Union(_) => "Object".to_owned(),
        Type::Boolean => "Boolean".to_owned(),
        Type::Integer(Whole::Exact | Whole::Signed) => "Long".to_owned(),
        Type::Integer(Whole::Unsigned | Whole::Huge) => "BigInteger".to_owned(),
        Type::Number => "Double".to_owned(),
        Type::Text => "String".to_owned(),
        Type::List(inner) => format!("List<{}>", name(model, inner)),
        Type::Object(position) => model.object_name(*position).to_owned(),
        Type::Nullable(inner) => name(model, inner),
    }
}
