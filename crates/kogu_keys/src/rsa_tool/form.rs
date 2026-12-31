//! The texts for a ciphertext and for a signature.

use kogu_tool::{Choice, Problem, format};

use crate::bytes;

/// The field with the form.
pub const FORM: &str = "as";
pub const BASE64: &str = "base64";
pub const HEXADECIMAL: &str = "hex";
pub const FORMS: &[Choice] = &[
    Choice::new(BASE64, "Base64"),
    Choice::new(HEXADECIMAL, "Hexadecimal"),
];

/// Writes bytes in the selected form.
pub fn write(content: &[u8], form: &str) -> String {
    match form {
        HEXADECIMAL => bytes::hex(content),
        _ => bytes::base64(content),
    }
}

/// Reads a text in the selected form. The result has the length of the key. `noun` names
/// the value for the user.
///
/// # Errors
///
/// Returns a problem if the text has another form, or if the value has another length.
pub fn read(text: &str, form: &str, length: usize, noun: &str) -> Result<Vec<u8>, Problem> {
    let (content, name, other, other_name) = match form {
        HEXADECIMAL => (
            bytes::from_hex(text),
            "hexadecimal",
            bytes::from_base64(text),
            "Base64",
        ),
        _ => (
            bytes::from_base64(text),
            "Base64",
            bytes::from_hex(text),
            "Hexadecimal",
        ),
    };
    match content {
        Some(content) if content.len() == length => Ok(content),
        // Hexadecimal digits are also correct Base64, so only the length shows the form.
        _ if other.is_some_and(|other| other.len() == length) => {
            Err(Problem::new(format!("The {noun} is not {name}."))
                .hint(format!("Select {other_name}.")))
        }
        Some(content) => Err(wrong_length(content.len(), length, noun)),
        None => Err(Problem::new(format!("The {noun} is not {name}."))
            .hint(format!("Copy the complete {noun} again."))),
    }
}

/// Reads a text in one of the two forms. The length of the key shows the form.
///
/// # Errors
///
/// Returns a problem if the value has another length than the key.
pub fn detect(text: &str, length: usize, noun: &str) -> Result<Vec<u8>, Problem> {
    let forms = [bytes::from_hex(text), bytes::from_base64(text)];
    let mut found = forms.into_iter().flatten().peekable();
    let Some(first) = found.peek().map(Vec::len) else {
        return Err(
            Problem::new(format!("The {noun} is not Base64 and not hexadecimal."))
                .hint(format!("Copy the complete {noun} again.")),
        );
    };
    found
        .find(|content| content.len() == length)
        .ok_or_else(|| wrong_length(first, length, noun))
}

fn wrong_length(actual: usize, expected: usize, noun: &str) -> Problem {
    Problem::new(format!(
        "The {noun} has {}, but the key needs {}.",
        format::count(actual, "byte"),
        format::count(expected, "byte")
    ))
    .hint(format!("Copy the complete {noun}, or paste another key."))
}
