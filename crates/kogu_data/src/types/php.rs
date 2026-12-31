//! Classes of PHP 8.2 or later with the attributes of the Symfony Serializer.

use kogu_tool::Language;

use super::{
    Rules, alias_comment, braces, is_hidden, literal,
    model::{Declaration, Model, Property, Type},
    names::{camel, property_names},
    push_all,
};
use crate::{output::Output, shape::Whole};

pub(super) static RULES: Rules = Rules {
    language: Language::Php,
    // The case of a class name has no effect in PHP.
    reserved: &[
        "abstract",
        "and",
        "array",
        "as",
        "bool",
        "break",
        "callable",
        "case",
        "catch",
        "class",
        "clone",
        "const",
        "continue",
        "declare",
        "default",
        "die",
        "do",
        "echo",
        "else",
        "elseif",
        "empty",
        "enddeclare",
        "endfor",
        "endforeach",
        "endif",
        "endswitch",
        "endwhile",
        "enum",
        "eval",
        "exit",
        "extends",
        "false",
        "final",
        "finally",
        "float",
        "fn",
        "for",
        "foreach",
        "function",
        "global",
        "goto",
        "if",
        "implements",
        "include",
        "include_once",
        "instanceof",
        "insteadof",
        "int",
        "interface",
        "isset",
        "iterable",
        "list",
        "match",
        "mixed",
        "namespace",
        "never",
        "new",
        "null",
        "numeric",
        "object",
        "or",
        "parent",
        "print",
        "private",
        "protected",
        "public",
        "readonly",
        "require",
        "require_once",
        "resource",
        "return",
        "self",
        "SerializedName",
        "static",
        "string",
        "switch",
        "throw",
        "trait",
        "true",
        "try",
        "unset",
        "use",
        "var",
        "void",
        "while",
        "xor",
        "yield",
    ],
    has_unions: true,
    loss: Some((
        Whole::Unsigned,
        "json_decode of PHP changes the digits of whole numbers with more than 64 bits.",
    )),
    write,
};

/// The variable for the object itself.
const FORBIDDEN: &[&str] = &["this"];

fn write(model: &Model, output: &mut Output) {
    output.push("<?php\n\ndeclare(strict_types=1);\n");
    let has_names = model.declarations.iter().any(|item| {
        let names = property_names(item.keys(), camel, FORBIDDEN);
        item.keys().zip(names).any(|(key, name)| key != name)
    });
    if has_names {
        output.push("\nuse Symfony\\Component\\Serializer\\Attribute\\SerializedName;\n");
    }
    if model.needs_alias() {
        output.push("\n");
        output.push(&alias_comment(model, &described(model, &model.root)));
    }
    let declarations = model.declarations.iter().map(|item| declare(model, item));
    push_all(output, declarations, true);
}

fn declare(model: &Model, declaration: &Declaration) -> String {
    let title = &declaration.name;
    if declaration.properties.is_empty() {
        return format!("final readonly class {title}\n{{\n}}\n");
    }
    let names = property_names(declaration.keys(), camel, FORBIDDEN);
    let mut members: Vec<_> = declaration.properties.iter().zip(names).collect();
    // A parameter with a default value must come after the other ones.
    members.sort_by_key(|(property, _)| property.is_optional);
    let mut parameters = String::new();
    let mut comment = String::new();
    for (property, member) in &members {
        if has_list(&property.kind) {
            let mut kind = described(model, &property.kind);
            if property.is_optional && property.kind.without_null().1 {
                kind += "|null";
            }
            comment += &format!("     * @param {kind} ${member}\n");
        }
        if *member != property.key {
            let key = key(&property.key);
            parameters += &format!("        #[SerializedName({key})]\n");
        }
        let default = if property.is_optional { " = null" } else { "" };
        parameters += &format!(
            "        public {} ${member}{default},\n",
            declared(model, property)
        );
    }
    if !comment.is_empty() {
        comment = format!("    /**\n{comment}     */\n");
    }
    format!(
        "final readonly class {title}\n{{\n{comment}    public function __construct(\n\
         {parameters}    ) {{\n    }}\n}}\n"
    )
}

/// Returns a key between quotation marks. The single ones are usual, but they have no
/// sequence for a hidden character.
fn key(key: &str) -> String {
    if key.chars().any(is_hidden) {
        literal(key, &['$'], braces)
    } else {
        format!("'{}'", key.replace('\\', "\\\\").replace('\'', "\\'"))
    }
}

fn has_list(kind: &Type) -> bool {
    match kind.without_null().0 {
        Type::List(_) => true,
        Type::Union(types) => types.iter().any(|kind| matches!(kind, Type::List(_))),
        _ => false,
    }
}

/// Returns the type of a parameter. PHP has no type for the entries of a list.
fn declared(model: &Model, property: &Property) -> String {
    let (kind, is_nullable) = property.kind.without_null();
    let name = |kind: &Type| match kind {
        Type::List(_) => "array".to_owned(),
        kind => described(model, kind),
    };
    let text = match kind {
        Type::Union(types) => types.iter().map(name).collect::<Vec<_>>().join("|"),
        kind => name(kind),
    };
    if !(is_nullable || property.is_optional) || *kind == Type::Any {
        text
    } else if text.contains('|') {
        format!("{text}|null")
    } else {
        format!("?{text}")
    }
}

/// Returns a type for a comment.
fn described(model: &Model, kind: &Type) -> String {
    match kind {
        Type::Any => "mixed".to_owned(),
        Type::Boolean => "bool".to_owned(),
        Type::Integer(Whole::Exact | Whole::Signed) => "int".to_owned(),
        // PHP reads a whole number with more than 64 bits as a number with a fraction.
        Type::Integer(Whole::Unsigned | Whole::Huge) => "int|float".to_owned(),
        Type::Number => "float".to_owned(),
        Type::Text => "string".to_owned(),
        Type::List(inner) => format!("list<{}>", described(model, inner)),
        Type::Object(position) => model.object_name(*position).to_owned(),
        Type::Union(types) => {
            let types: Vec<_> = types.iter().map(|kind| described(model, kind)).collect();
            types.join("|")
        }
        Type::Nullable(inner) => format!("{}|null", described(model, inner)),
    }
}
