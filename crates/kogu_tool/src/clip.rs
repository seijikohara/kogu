//! What the user pastes or drops.

use std::{fmt, path::PathBuf, sync::Arc};

use crate::Input;

/// A value that the user pasted or dropped on the start page.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Clip<'a> {
    /// A text without spaces at both ends. It is never empty.
    Text(&'a str),
    /// Files and folders. The list is never empty.
    Paths(&'a [PathBuf]),
    /// The bytes of an image, for example a PNG. A tool can use them in its input without a
    /// copy.
    Picture(&'a Arc<[u8]>),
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

/// A value that moves from one tool to another, or from macOS to a tool.
#[derive(Clone, PartialEq, Eq)]
pub enum Clipping {
    /// A text.
    Text {
        /// The text.
        text: Arc<str>,
        /// Whether the window must not show the text.
        is_secret: bool,
    },
    /// Files and folders.
    Paths(Vec<PathBuf>),
    /// The bytes of an image, for example a PNG.
    Picture(Arc<[u8]>),
}

/// The value can be a secret, so the output contains only its size.
impl fmt::Debug for Clipping {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text { text, is_secret } => write!(
                formatter,
                "Text({} bytes, is_secret: {is_secret})",
                text.len()
            ),
            Self::Paths(paths) => write!(formatter, "Paths({})", paths.len()),
            Self::Picture(bytes) => write!(formatter, "Picture({} bytes)", bytes.len()),
        }
    }
}

impl Clipping {
    /// Creates a text that the window can show.
    pub fn text(text: impl Into<Arc<str>>) -> Self {
        Self::Text {
            text: text.into(),
            is_secret: false,
        }
    }

    /// Returns the value for [`crate::Tool::recognize`], or `None` for an empty value.
    /// The spaces at both ends of a text are not a part of the value.
    pub fn as_clip(&self) -> Option<Clip<'_>> {
        match self {
            Self::Text { text, .. } => {
                let text = text.trim();
                (!text.is_empty()).then_some(Clip::Text(text))
            }
            Self::Paths(paths) => (!paths.is_empty()).then_some(Clip::Paths(paths)),
            Self::Picture(bytes) => (!bytes.is_empty()).then_some(Clip::Picture(bytes)),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_value_is_no_clip() {
        assert_eq!(Clipping::text(" a b\n").as_clip(), Some(Clip::Text("a b")));
        assert_eq!(Clipping::text(" \n").as_clip(), None);
        assert_eq!(Clipping::Paths(Vec::new()).as_clip(), None);
        assert_eq!(Clipping::Picture(Arc::from([])).as_clip(), None);
    }

    #[test]
    fn the_debug_output_contains_no_content() {
        let output = format!("{:?}", Clipping::text("hunter2"));
        assert!(!output.contains("hunter2"), "{output}");
    }
}
