//! Creates type declarations for a program from an example.

mod csharp;
mod go;
mod java;
mod kotlin;
mod model;
mod names;
mod php;
mod python;
mod rust;
mod swift;
mod typescript;

use kogu_tool::{Choice, Control, Language, Problem};

use crate::{
    output::Output,
    shape::{Shape, Whole},
};
use model::Model;

/// The rules of a language.
struct Rules {
    language: Language,
    /// The names that a new type cannot have.
    reserved: &'static [&'static str],
    /// Whether the language has a type for one of several types.
    has_unions: bool,
    /// The smallest numbers that lose digits, and a sentence for the user.
    loss: Option<(Whole, &'static str)>,
    write: fn(&Model, &mut Output),
}

/// The languages in the window.
pub const LANGUAGES: &[Choice] = &[
    Choice::new("typescript", "TypeScript"),
    Choice::new("rust", "Rust"),
    Choice::new("go", "Go"),
    Choice::new("java", "Java"),
    Choice::new("kotlin", "Kotlin"),
    Choice::new("csharp", "C#"),
    Choice::new("swift", "Swift"),
    Choice::new("python", "Python"),
    Choice::new("php", "PHP"),
];

fn rules(id: &str) -> &'static Rules {
    match id {
        "rust" => &rust::RULES,
        "go" => &go::RULES,
        "java" => &java::RULES,
        "kotlin" => &kotlin::RULES,
        "csharp" => &csharp::RULES,
        "swift" => &swift::RULES,
        "python" => &python::RULES,
        "php" => &php::RULES,
        _ => &typescript::RULES,
    }
}

/// Type declarations.
#[derive(Debug)]
pub struct Code {
    /// The text.
    pub output: Output,
    /// The language of the text.
    pub language: Language,
    /// A sentence about numbers that lose digits.
    pub loss: Option<&'static str>,
}

/// Creates the declarations for a shape. `language` is a choice in [`LANGUAGES`].
///
/// # Errors
///
/// Returns a problem if the shape needs too many types, or if the user canceled the tool.
pub fn create(
    shape: Shape,
    language: &str,
    name: &str,
    control: &Control,
) -> Result<Code, Problem> {
    let rules = rules(language);
    let largest = largest(&shape);
    let loss = rules.loss.filter(|(size, _)| largest >= Some(*size));
    let model = Model::new(shape, name, rules.reserved, rules.has_unions, control)?;
    let mut output = Output::default();
    (rules.write)(&model, &mut output);
    Ok(Code {
        output,
        language: rules.language,
        loss: loss.map(|(_, text)| text),
    })
}

/// Returns the size of the largest whole number.
fn largest(shape: &Shape) -> Option<Whole> {
    let items = shape.items.as_deref().and_then(largest);
    let fields = shape.object.iter().flat_map(|object| &object.fields);
    let fields = fields.filter_map(|field| largest(&field.shape)).max();
    shape.whole.max(items).max(fields)
}

/// Returns whether a reader cannot see a character. Some of the characters change the
/// direction of a text, so they can hide code.
fn is_hidden(character: char) -> bool {
    character.is_control()
        || matches!(
            character,
            '\u{2028}' | '\u{2029}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
        )
}

/// Returns a text between quotation marks.
///
/// The characters in `signs` get a backslash. `escape` returns the sequence for a character
/// that a reader cannot see.
fn literal(text: &str, signs: &[char], escape: fn(char) -> String) -> String {
    let mut result = String::from('"');
    for character in text.chars() {
        match character {
            '\n' => result.push_str("\\n"),
            '\r' => result.push_str("\\r"),
            '\t' => result.push_str("\\t"),
            _ if is_hidden(character) => result.push_str(&escape(character)),
            _ => {
                if matches!(character, '"' | '\\') || signs.contains(&character) {
                    result.push('\\');
                }
                result.push(character);
            }
        }
    }
    result.push('"');
    result
}

/// Returns an escape sequence with four digits. Each character in [`literal`] has at most
/// four.
fn four_digits(character: char) -> String {
    format!("\\u{:04x}", u32::from(character))
}

/// Returns an escape sequence with braces.
fn braces(character: char) -> String {
    format!("\\u{{{:x}}}", u32::from(character))
}

/// Returns a comment for a language that has no other name for a type.
fn alias_comment(model: &Model, kind: &str) -> String {
    format!("// {} is {kind}.\n", model.name)
}

/// Adds the declarations with an empty line between them.
fn push_all(
    output: &mut Output,
    declarations: impl Iterator<Item = String>,
    mut needs_space: bool,
) {
    for declaration in declarations {
        if output.is_full {
            return;
        }
        if needs_space {
            output.push("\n");
        }
        needs_space = true;
        output.push(&declaration);
    }
}
