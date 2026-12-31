//! The result of a tool.

use std::{fmt, ops::Range, path::PathBuf, sync::Arc};

use crate::Language;

/// The meaning of a text or of a value. The window shows it with a color and with an
/// icon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tone {
    /// Information without a rating.
    #[default]
    Plain,
    /// The value is correct.
    Good,
    /// The user must look at the value.
    Caution,
    /// The value is wrong or dangerous.
    Bad,
}

/// A text that the user can copy, save, and use in another tool.
#[derive(Clone, PartialEq, Eq)]
pub struct Text {
    /// The title above the text.
    pub title: String,
    /// The text.
    pub content: String,
    /// The language for the colors.
    pub language: Language,
    /// The name of a saved file without an extension, such as `formatted`.
    pub file_name: &'static str,
    /// The extension of a saved file without a dot. A file with an empty extension has
    /// only its name.
    pub extension: &'static str,
    /// Whether the window hides the text until the user asks for it. A copy of the text
    /// also has a mark for clipboard managers.
    pub is_secret: bool,
}

/// The text can be a secret, so the output contains only its length.
impl fmt::Debug for Text {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Text")
            .field("title", &self.title)
            .field("language", &self.language)
            .field("bytes", &self.content.len())
            .field("is_secret", &self.is_secret)
            .finish_non_exhaustive()
    }
}

impl Text {
    /// Creates a text. The language decides the extension of a saved file.
    pub fn new(
        title: impl Into<String>,
        content: impl Into<String>,
        language: Language,
        file_name: &'static str,
    ) -> Self {
        Self {
            title: title.into(),
            content: content.into(),
            language,
            file_name,
            extension: language.extension(),
            is_secret: false,
        }
    }

    /// Selects another extension for a saved file, such as `pub`. An empty text removes
    /// the extension.
    #[must_use]
    pub fn extension(mut self, extension: &'static str) -> Self {
        self.extension = extension;
        self
    }

    /// Returns the name of a saved file.
    pub fn save_name(&self) -> String {
        if self.extension.is_empty() {
            self.file_name.to_owned()
        } else {
            format!("{}.{}", self.file_name, self.extension)
        }
    }

    /// Hides the text.
    #[must_use]
    pub fn secret(mut self) -> Self {
        self.is_secret = true;
        self
    }
}

/// A name and a value. The user can copy the value and use it in another tool.
#[derive(Clone, PartialEq, Eq)]
pub struct Fact {
    /// The name, such as `Expires`.
    pub name: String,
    /// The value.
    pub value: String,
    /// The meaning of the value.
    pub tone: Tone,
    /// An explanation next to the value, such as `3 days ago`.
    pub note: String,
    /// Whether the window hides the value until the user asks for it.
    pub is_secret: bool,
}

/// The value can be a secret, so the output contains only the name.
impl fmt::Debug for Fact {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Fact")
            .field("name", &self.name)
            .field("tone", &self.tone)
            .finish_non_exhaustive()
    }
}

impl Fact {
    /// Creates a value without a rating.
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
            tone: Tone::Plain,
            note: String::new(),
            is_secret: false,
        }
    }

    /// Adds the meaning.
    #[must_use]
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// Adds an explanation.
    #[must_use]
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = note.into();
        self
    }

    /// Hides the value.
    #[must_use]
    pub fn secret(mut self) -> Self {
        self.is_secret = true;
        self
    }
}

/// A list of names and values.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// The title above the list.
    pub title: String,
    /// The rows.
    pub facts: Vec<Fact>,
}

/// A column of a table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    /// The title.
    pub title: String,
    /// Whether the values are numbers. They are on the right side.
    pub is_number: bool,
    /// Whether the values are code. They have a font with equal widths.
    pub is_code: bool,
}

impl Column {
    /// Creates a column with texts.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            is_number: false,
            is_code: false,
        }
    }

    /// Creates a column with code.
    pub fn code(title: impl Into<String>) -> Self {
        Self {
            is_code: true,
            ..Self::new(title)
        }
    }

    /// Creates a column with numbers.
    pub fn number(title: impl Into<String>) -> Self {
        Self {
            is_number: true,
            ..Self::new(title)
        }
    }
}

/// A value in a table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    /// The text.
    pub text: String,
    /// The number for the order of the rows. The text decides between equal numbers, and
    /// without a number.
    pub order: Option<f64>,
    /// The meaning.
    pub tone: Tone,
}

impl Cell {
    /// Creates a value with a number for the order, such as `1.2 KB`.
    pub fn ordered(text: impl Into<String>, order: f64) -> Self {
        Self {
            text: text.into(),
            order: Some(order),
            tone: Tone::Plain,
        }
    }

    /// Adds the meaning.
    #[must_use]
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }
}

impl From<&str> for Cell {
    fn from(text: &str) -> Self {
        Self::from(text.to_owned())
    }
}

impl From<String> for Cell {
    fn from(text: String) -> Self {
        Self {
            text,
            ..Self::default()
        }
    }
}

/// A table that the user can sort and filter.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    /// The title above the table.
    pub title: String,
    /// The columns.
    pub columns: Vec<Column>,
    /// The rows. Each row has a value for each column.
    pub rows: Vec<Vec<Cell>>,
}

/// An image.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    /// The title above the image.
    pub title: String,
    /// The bytes of a PNG, JPEG, WebP, GIF, BMP, TIFF, or SVG file.
    pub content: Arc<[u8]>,
    /// The name of a saved file with the extension.
    pub file_name: String,
}

impl fmt::Debug for Picture {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Picture")
            .field("title", &self.title)
            .field("bytes", &self.content.len())
            .field("file_name", &self.file_name)
            .finish()
    }
}

/// A sentence about the result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    /// The meaning.
    pub tone: Tone,
    /// A complete sentence.
    pub text: String,
}

/// A bar that shows a part of a whole.
#[derive(Clone, Debug, PartialEq)]
pub struct Meter {
    /// The title, such as `Strength`.
    pub title: String,
    /// The part from 0 to 1.
    pub share: f32,
    /// The value next to the bar, such as `92 bits`.
    pub value: String,
    /// The meaning.
    pub tone: Tone,
}

/// A colored part of a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    /// The bytes of the text.
    pub range: Range<usize>,
    /// The number of the color. Marks with the same number have the same color.
    pub color: usize,
    /// The text that appears next to the pointer, such as `Group 1: year`.
    pub label: String,
}

/// A text with colored parts, such as the matches of a search.
#[derive(Clone, PartialEq, Eq)]
pub struct Marks {
    /// The title above the text.
    pub title: String,
    /// The text.
    pub content: String,
    /// The parts in the order of the text. A part can be inside another part.
    pub marks: Vec<Mark>,
}

impl fmt::Debug for Marks {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Marks")
            .field("title", &self.title)
            .field("bytes", &self.content.len())
            .field("marks", &self.marks)
            .finish()
    }
}

/// One side of a row in a comparison.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffLine {
    /// The number of the line. It starts at 1.
    pub number: usize,
    /// The text without the end of the line.
    pub text: String,
    /// The bytes that differ from the other side.
    pub changes: Vec<Range<usize>>,
}

/// A row in a comparison. A row with one side is an added or a removed line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffRow {
    /// The line of the first text.
    pub left: Option<DiffLine>,
    /// The line of the second text.
    pub right: Option<DiffLine>,
    /// Whether both sides are equal for the comparison. The texts can differ, for
    /// example if the comparison ignores spaces.
    pub is_equal: bool,
}

/// A comparison of two texts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Diff {
    /// The title of the first text.
    pub left: String,
    /// The title of the second text.
    pub right: String,
    /// All rows in the order of the texts. The window can hide equal rows.
    pub rows: Vec<DiffRow>,
}

/// An entry of a tree.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TreeNode {
    /// The name.
    pub label: String,
    /// The value next to the name, such as a size.
    pub detail: String,
    /// The part of the parent from 0 to 1. The window shows it as a bar.
    pub share: Option<f32>,
    /// The meaning.
    pub tone: Tone,
    /// The file or the folder of the entry. The window can show it in the Finder.
    pub path: Option<PathBuf>,
    /// The entries below.
    pub children: Vec<Self>,
}

/// Entries that contain other entries.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tree {
    /// The title above the tree.
    pub title: String,
    /// The entries at the top.
    pub roots: Vec<TreeNode>,
}

/// Bytes with their numbers and characters.
#[derive(Clone, PartialEq, Eq)]
pub struct Bytes {
    /// The title above the bytes.
    pub title: String,
    /// The bytes.
    pub content: Arc<[u8]>,
    /// The position of the first byte in its file.
    pub start: u64,
}

impl fmt::Debug for Bytes {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Bytes")
            .field("title", &self.title)
            .field("bytes", &self.content.len())
            .field("start", &self.start)
            .finish()
    }
}

/// A file that the user can save.
#[derive(Clone, PartialEq, Eq)]
pub struct Download {
    /// The name of the file with the extension.
    pub file_name: String,
    /// The bytes.
    pub content: Arc<[u8]>,
    /// Information about the file, such as `PNG, 800 × 600`.
    pub detail: String,
}

impl fmt::Debug for Download {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Download")
            .field("file_name", &self.file_name)
            .field("bytes", &self.content.len())
            .field("detail", &self.detail)
            .finish()
    }
}

/// A file in a list. The user can show it in the Finder, and move it to the Trash after
/// a question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileEntry {
    /// The complete path.
    pub path: PathBuf,
    /// Information about the file, such as the date.
    pub detail: String,
    /// Whether the tool suggests to remove the file. The user decides.
    pub is_selected: bool,
}

/// Files that belong together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileGroup {
    /// The title, such as `3 copies`.
    pub title: String,
    /// Information about the group, such as `12 MB each`.
    pub detail: String,
    /// The files.
    pub files: Vec<FileEntry>,
}

/// Groups of files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Files {
    /// The title above the groups.
    pub title: String,
    /// The groups.
    pub groups: Vec<FileGroup>,
}

/// A part of a result.
#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    /// A sentence.
    Note(Note),
    /// Names and values.
    Facts(Facts),
    /// A text.
    Text(Text),
    /// A table.
    Table(Table),
    /// An image.
    Picture(Picture),
    /// A part of a whole.
    Meter(Meter),
    /// A text with colored parts.
    Marks(Marks),
    /// A comparison.
    Diff(Diff),
    /// Entries that contain other entries.
    Tree(Tree),
    /// Bytes.
    Bytes(Bytes),
    /// A formatted Markdown text.
    Markdown(String),
    /// Groups of files.
    Files(Files),
    /// A file to save.
    Download(Download),
}

macro_rules! parts {
    ($($type:ident),*) => {
        $(impl From<$type> for Part {
            fn from(part: $type) -> Self {
                Self::$type(part)
            }
        })*
    };
}

parts!(
    Note, Facts, Text, Table, Picture, Meter, Marks, Diff, Tree, Bytes, Files, Download
);

/// The result of a tool. The window shows the parts from the top to the bottom.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// The parts.
    pub parts: Vec<Part>,
}

impl Report {
    /// Creates a result without a part.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a part.
    #[must_use]
    pub fn with(mut self, part: impl Into<Part>) -> Self {
        self.push(part);
        self
    }

    /// Adds a sentence.
    #[must_use]
    pub fn note(self, tone: Tone, text: impl Into<String>) -> Self {
        let text = text.into();
        self.with(Note { tone, text })
    }

    /// Adds a list of names and values.
    #[must_use]
    pub fn facts(self, title: impl Into<String>, facts: Vec<Fact>) -> Self {
        let title = title.into();
        self.with(Facts { title, facts })
    }

    /// Adds a part.
    pub fn push(&mut self, part: impl Into<Part>) {
        self.parts.push(part.into());
    }

    /// Returns the first text, or an empty text. The function is for tests and for the
    /// command that copies the result.
    pub fn first_text(&self) -> &str {
        let text = self.parts.iter().find_map(|part| match part {
            Part::Text(text) => Some(text.content.as_str()),
            _ => None,
        });
        text.unwrap_or_default()
    }

    /// Returns the value of the first fact with the name.
    pub fn fact(&self, name: &str) -> Option<&str> {
        self.parts.iter().find_map(|part| match part {
            Part::Facts(facts) => {
                let fact = facts.facts.iter().find(|fact| fact.name == name)?;
                Some(fact.value.as_str())
            }
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_returns_its_first_text_and_its_facts() {
        let report = Report::new()
            .note(Tone::Good, "The token is valid.")
            .facts("Header", vec![Fact::new("Algorithm", "HS256")])
            .with(Text::new("Payload", "{}", Language::Json, "payload"))
            .with(Text::new("Other", "[]", Language::Json, "other"));
        assert_eq!(report.first_text(), "{}");
        assert_eq!(report.fact("Algorithm"), Some("HS256"));
        assert_eq!(report.fact("Type"), None);
        assert_eq!(Report::new().first_text(), "");
    }

    #[test]
    fn a_text_can_have_another_extension() {
        let key = Text::new("Key", "", Language::Pem, "id_rsa");
        assert_eq!(key.save_name(), "id_rsa.pem");
        assert_eq!(key.clone().extension("pub").save_name(), "id_rsa.pub");
        assert_eq!(key.extension("").save_name(), "id_rsa");
    }

    #[test]
    fn the_debug_output_contains_no_content() {
        let report = Report::new()
            .facts("Key", vec![Fact::new("Password", "hunter2").secret()])
            .with(Text::new("Key", "BEGIN KEY", Language::Plain, "key").secret());
        let output = format!("{report:?}");
        assert!(
            !output.contains("hunter2") && !output.contains("BEGIN"),
            "{output}"
        );
    }
}
