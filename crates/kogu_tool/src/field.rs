//! The fields of a tool.

use crate::Language;

/// A value that the user can select.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    /// Identifies the value in the code.
    pub id: &'static str,
    /// The text in the window.
    pub label: &'static str,
}

impl Choice {
    /// Creates a choice.
    pub const fn new(id: &'static str, label: &'static str) -> Self {
        Self { id, label }
    }
}

/// What the user can choose from the disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wants {
    /// One file.
    File,
    /// One or more files.
    Files,
    /// One folder.
    Folder,
    /// One or more folders.
    Folders,
    /// One or more files and folders.
    Any,
}

/// The type of a field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A text with several lines. The value is [`crate::Value::Text`].
    Text {
        /// The language of the text.
        language: Language,
    },
    /// A text with several lines, or a file. The value is [`crate::Value::Text`] or
    /// [`crate::Value::Paths`]. [`crate::Input::content`] reads both.
    Content {
        /// The language of the text.
        language: Language,
    },
    /// A text with one line.
    Line,
    /// A text with one line that the window hides.
    Secret,
    /// One of several values.
    Choice {
        /// All values.
        choices: &'static [Choice],
        /// The first selected value.
        default: &'static str,
    },
    /// A value that is on or off.
    Switch {
        /// The first state.
        default: bool,
    },
    /// A whole number.
    Number {
        /// The first number.
        default: i64,
        /// The lowest number.
        minimum: i64,
        /// The highest number.
        maximum: i64,
    },
    /// Files or folders.
    Paths {
        /// What the user can choose.
        wants: Wants,
        /// Whether the value can also be a [`crate::Value::Picture`]. An image from the
        /// clipboard has no file.
        or_picture: bool,
    },
    /// Rows with a name and a value, such as the headers of a request.
    Pairs {
        /// The names that the window offers.
        names: &'static [&'static str],
        /// The values that the window offers.
        values: &'static [&'static str],
    },
}

/// One field in the form of a tool.
///
/// The window puts the types [`Kind::Choice`], [`Kind::Switch`], and [`Kind::Number`]
/// into a row above the form. All other types are in the form, in the order of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    /// Identifies the field in the [`crate::Input`]. Two fields of a tool with the same
    /// identifier have the same meaning, so the value stays after a change of the mode.
    pub id: &'static str,
    /// The text above the field.
    pub label: &'static str,
    /// The text in the empty field.
    pub hint: &'static str,
    /// An explanation below the field. Empty if the label is sufficient.
    pub help: &'static str,
    /// The texts that the window offers for a [`Kind::Line`], such as time zones. The
    /// user can also type another text.
    pub suggestions: &'static [&'static str],
    /// The text of a [`Kind::Line`] until the user changes the field.
    pub prefill: &'static str,
    /// Whether the tool needs the value. The window runs a tool only after all required
    /// fields have a value.
    pub is_required: bool,
    /// The type.
    pub kind: Kind,
}

impl Field {
    const fn new(id: &'static str, label: &'static str, is_required: bool, kind: Kind) -> Self {
        Self {
            id,
            label,
            hint: "",
            help: "",
            suggestions: &[],
            prefill: "",
            is_required,
            kind,
        }
    }

    /// Creates a required text with several lines.
    pub const fn text(id: &'static str, label: &'static str, language: Language) -> Self {
        Self::new(id, label, true, Kind::Text { language })
    }

    /// Creates a required text or file.
    pub const fn content(id: &'static str, label: &'static str, language: Language) -> Self {
        Self::new(id, label, true, Kind::Content { language })
    }

    /// Creates a required text with one line.
    pub const fn line(id: &'static str, label: &'static str) -> Self {
        Self::new(id, label, true, Kind::Line)
    }

    /// Creates a required text that the window hides.
    pub const fn secret(id: &'static str, label: &'static str) -> Self {
        Self::new(id, label, true, Kind::Secret)
    }

    /// Creates a choice. The first value is the default.
    ///
    /// # Panics
    ///
    /// Panics if there is no choice.
    pub const fn choice(id: &'static str, label: &'static str, choices: &'static [Choice]) -> Self {
        let default = choices[0].id;
        Self::new(id, label, false, Kind::Choice { choices, default })
    }

    /// Creates a switch.
    pub const fn switch(id: &'static str, label: &'static str, default: bool) -> Self {
        Self::new(id, label, false, Kind::Switch { default })
    }

    /// Creates a number from `minimum` to `maximum`.
    pub const fn number(
        id: &'static str,
        label: &'static str,
        default: i64,
        minimum: i64,
        maximum: i64,
    ) -> Self {
        let kind = Kind::Number {
            default,
            minimum,
            maximum,
        };
        Self::new(id, label, false, kind)
    }

    /// Creates a required list of files or folders.
    pub const fn paths(id: &'static str, label: &'static str, wants: Wants) -> Self {
        let kind = Kind::Paths {
            wants,
            or_picture: false,
        };
        Self::new(id, label, true, kind)
    }

    /// Lets a list of files also take an image from the clipboard.
    ///
    /// # Panics
    ///
    /// Panics if the field is not a list of files.
    pub const fn or_picture(mut self) -> Self {
        match &mut self.kind {
            Kind::Paths { or_picture, .. } => *or_picture = true,
            _ => panic!("only a list of files takes an image"),
        }
        self
    }

    /// Creates an optional list of names and values. The window offers the texts in
    /// `names` and `values`, and accepts all others.
    pub const fn pairs(
        id: &'static str,
        label: &'static str,
        names: &'static [&'static str],
        values: &'static [&'static str],
    ) -> Self {
        Self::new(id, label, false, Kind::Pairs { names, values })
    }

    /// Sets the text in the empty field.
    pub const fn hint(mut self, hint: &'static str) -> Self {
        self.hint = hint;
        self
    }

    /// Sets the explanation below the field.
    pub const fn help(mut self, help: &'static str) -> Self {
        self.help = help;
        self
    }

    /// Offers texts for a field with one line.
    pub const fn suggest(mut self, suggestions: &'static [&'static str]) -> Self {
        self.suggestions = suggestions;
        self
    }

    /// Sets the first text of a field with one line. Prefer the function to a default that
    /// only the tool knows, because the user can see and remove the text.
    pub const fn prefill(mut self, text: &'static str) -> Self {
        self.prefill = text;
        self
    }

    /// Lets the tool run without a value.
    pub const fn optional(mut self) -> Self {
        self.is_required = false;
        self
    }

    /// Selects another first value of a choice.
    ///
    /// # Panics
    ///
    /// Panics if the field is not a choice.
    pub const fn preselect(mut self, id: &'static str) -> Self {
        match &mut self.kind {
            Kind::Choice { default, .. } => *default = id,
            _ => panic!("only a choice has a preselected value"),
        }
        self
    }
}
