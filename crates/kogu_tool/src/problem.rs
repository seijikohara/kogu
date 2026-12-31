//! The reasons why a tool has no result.

use std::{io, ops::Range, path::Path};

use crate::format;

/// The reason why a tool has no result, and the next step of the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// What is wrong, as a complete sentence, such as `The key "a" occurs twice.`
    pub message: String,
    /// What the user can do, as a complete sentence. Empty if the message already
    /// shows the next step.
    pub hint: String,
    /// The field with the wrong value.
    pub field: Option<&'static str>,
    /// The wrong bytes in the text of the field. The window shows the line and the
    /// column, and moves the caret after a click.
    pub place: Option<Range<usize>>,
    is_canceled: bool,
}

impl Problem {
    /// Creates a problem with a complete sentence.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            hint: String::new(),
            field: None,
            place: None,
            is_canceled: false,
        }
    }

    /// Creates the result of a canceled tool. The window does not show it.
    pub fn canceled() -> Self {
        Self {
            is_canceled: true,
            ..Self::new("The tool did not finish.")
        }
    }

    /// Creates a problem for a file or a folder that the app cannot read.
    pub fn unreadable(path: &Path, error: &io::Error) -> Self {
        let name = format::file_name(path);
        match error.kind() {
            io::ErrorKind::NotFound => {
                Self::new(format!("{name} does not exist.")).hint("Choose the file again.")
            }
            io::ErrorKind::PermissionDenied => {
                Self::new(format!("macOS does not let Kogu read {name}."))
                    .hint("Check the permissions of the file in the Finder.")
            }
            io::ErrorKind::IsADirectory => {
                Self::new(format!("{name} is a folder.")).hint("Choose a file.")
            }
            _ => Self::new(format!("Kogu cannot read {name}. {error}.")),
        }
    }

    /// Adds the next step.
    #[must_use]
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = hint.into();
        self
    }

    /// Names the field with the wrong value.
    #[must_use]
    pub fn in_field(mut self, id: &'static str) -> Self {
        self.field = Some(id);
        self
    }

    /// Names the wrong bytes in the text of the field.
    #[must_use]
    pub fn at(mut self, place: Range<usize>) -> Self {
        self.place = Some(place);
        self
    }

    /// Returns whether the tool stopped because of the user.
    pub fn is_canceled(&self) -> bool {
        self.is_canceled
    }
}
