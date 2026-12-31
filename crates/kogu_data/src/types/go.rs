//! Structs of Go with tags for the package `encoding/json`.

use kogu_tool::Language;

use super::{
    Rules, braces, literal,
    model::{Declaration, Model, Type},
    names::{pascal_with, property_names},
    push_all,
};
use crate::{output::Output, shape::Whole};

pub(super) static RULES: Rules = Rules {
    language: Language::Go,
    reserved: &[],
    has_unions: false,
    loss: None,
    write,
};

/// The words that have only capital letters in a name. The list is from the linter Staticcheck.
const CAPITALS: &[&str] = &[
    "ACL", "API", "ASCII", "CPU", "CSS", "DNS", "EOF", "GUID", "HTML", "HTTP", "HTTPS", "ID", "IP",
    "JSON", "QPS", "RAM", "RPC", "SLA", "SMTP", "SQL", "SSH", "TCP", "TLS", "TTL", "UDP", "UI",
    "GID", "UID", "UUID", "URI", "URL", "UTF8", "VM", "XML", "XMPP", "XSRF", "XSS",
];

fn write(model: &Model, output: &mut Output) {
    output.push("package types\n");
    if model.has(|kind| *kind == Type::Integer(Whole::Huge)) {
        output.push("\nimport \"encoding/json\"\n");
    }
    if model.needs_alias() {
        let kind = name(model, &model.root);
        output.push(&format!("\ntype {} {kind}\n", exported(&model.name)));
    }
    let declarations = model.declarations.iter().map(|item| declare(model, item));
    push_all(output, declarations, true);
}

fn declare(model: &Model, declaration: &Declaration) -> String {
    let title = exported(&declaration.name);
    if declaration.properties.is_empty() {
        return format!("type {title} struct{{}}\n");
    }
    let names = property_names(declaration.keys(), field_name, &[]);
    let kinds: Vec<_> = declaration
        .properties
        .iter()
        .map(|property| {
            let (inner, is_nullable) = property.kind.without_null();
            let kind = name(model, inner);
            // An empty list and an empty value are already different from a missing one.
            let is_pointer = (property.is_optional || is_nullable)
                && !matches!(inner, Type::Any | Type::List(_));
            if is_pointer { format!("*{kind}") } else { kind }
        })
        .collect();
    let width = |texts: &[String]| texts.iter().map(|text| text.chars().count()).max();
    let name_width = width(&names).unwrap_or(0);
    let kind_width = width(&kinds).unwrap_or(0);
    let mut text = format!("type {title} struct {{\n");
    let mut notes = String::new();
    for ((property, field), kind) in declaration.properties.iter().zip(&names).zip(&kinds) {
        let key = &property.key;
        let tag = if !is_tag(key) {
            // The package has no way to write such a key.
            let key = literal(key, &[], braces);
            notes += &format!("// A tag cannot have the key {key}, so {field} needs own code.\n");
            "-".to_owned()
        } else if property.is_optional {
            format!("{key},omitempty")
        } else if key == "-" {
            // A tag with only a dash removes the field.
            "-,".to_owned()
        } else {
            key.clone()
        };
        text += &format!("\t{field:name_width$} {kind:kind_width$} `json:\"{tag}\"`\n");
    }
    notes + &text + "}\n"
}

/// Returns a name that other packages can use. They need a capital letter at the start.
fn exported(name: &str) -> String {
    if name.is_empty() || name.starts_with(char::is_uppercase) {
        name.to_owned()
    } else {
        format!("X{name}")
    }
}

fn field_name(key: &str) -> String {
    exported(&pascal_with(key, CAPITALS))
}

/// Returns whether the package `encoding/json` accepts a key in a tag. The signs are from the
/// function `isValidTag` of the package.
fn is_tag(key: &str) -> bool {
    !key.is_empty()
        && key.chars().all(|c| {
            c.is_ascii_digit()
                || unicode_ident::is_xid_start(c)
                || "!#$%&()*+-./:;<=>?@[]^_{|}~ ".contains(c)
        })
}

fn name(model: &Model, kind: &Type) -> String {
    match kind {
        Type::Any | Type::Union(_) => "any".to_owned(),
        Type::Boolean => "bool".to_owned(),
        Type::Integer(Whole::Exact | Whole::Signed) => "int64".to_owned(),
        Type::Integer(Whole::Unsigned) => "uint64".to_owned(),
        Type::Integer(Whole::Huge) => "json.Number".to_owned(),
        Type::Number => "float64".to_owned(),
        Type::Text => "string".to_owned(),
        Type::List(inner) => format!("[]{}", name(model, inner)),
        Type::Object(position) => exported(model.object_name(*position)),
        // A nil list is null, and an empty interface can be null.
        Type::Nullable(inner) => match **inner {
            Type::List(_) => name(model, inner),
            _ => format!("*{}", name(model, inner)),
        },
    }
}
