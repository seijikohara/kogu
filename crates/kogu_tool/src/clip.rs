//! What the user pastes or drops.

use std::{fmt, path::PathBuf};

use crate::Input;

/// A value that the user pasted or dropped on the start page.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Clip<'a> {
    /// A text without spaces at both ends. It is never empty.
    Text(&'a str),
    /// Files and folders. The list is never empty.
    Paths(&'a [PathBuf]),
    /// The bytes of an image, for example a PNG.
    Picture(&'a [u8]),
}

/// The value can be a secret, so the output contains only its size.
impl fmt::Debug for Clip<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(text) => write!(formatter, "Text({} bytes)", text.len()),
            Self::Paths(paths) => write!(formatter, "Paths({})", paths.len()),
            Self::Picture(bytes) => write!(formatter, "Picture({} bytes)", bytes.len()),
        }
    }
}

/// How certain a tool is about a value. The start page shows the most certain tool first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Confidence {
    /// Many other values have the same form, for example a number that can be a time.
    Possible,
    /// The form is typical, but not unique.
    Likely,
    /// The complete value follows the rules of its format.
    Certain,
}

/// What a tool sees in a value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recognition {
    /// How certain the tool is.
    pub confidence: Confidence,
    /// What the value is, as a phrase without a full stop, such as
    /// `JSON Web Token, expired 3 days ago`. The phrase contains no secret.
    pub description: String,
    /// The input that opens the tool with the value.
    pub input: Input,
}

impl Recognition {
    /// Creates a recognition.
    pub fn new(confidence: Confidence, description: impl Into<String>, input: Input) -> Self {
        Self {
            confidence,
            description: description.into(),
            input,
        }
    }
}
