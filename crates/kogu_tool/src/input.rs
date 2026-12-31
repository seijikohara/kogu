//! The values of the fields.

use std::{
    borrow::Cow,
    collections::BTreeMap,
    fmt, fs,
    io::Read as _,
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::{Field, Kind, Problem, format};

/// A row with a name and a value.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Pair {
    /// Whether the tool uses the row.
    pub is_on: bool,
    /// The name.
    pub name: String,
    /// The value.
    pub value: String,
}

impl Pair {
    /// Creates a row that the tool uses.
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            is_on: true,
            name: name.into(),
            value: value.into(),
        }
    }
}

/// The value can be a password, so the output contains only the name.
impl fmt::Debug for Pair {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Pair")
            .field("is_on", &self.is_on)
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// The value of a field.
#[derive(Clone, PartialEq, Eq)]
pub enum Value {
    /// The text of a field with one or several lines. A clone shares the text, because it
    /// can have several megabytes.
    Text(Arc<str>),
    /// The identifier of the selected choice.
    Choice(&'static str),
    /// The state of a switch.
    Switch(bool),
    /// A whole number.
    Number(i64),
    /// Files and folders.
    Paths(Vec<PathBuf>),
    /// The bytes of an image that is not a file, for example a pasted PNG. The value has
    /// the place of the files in a [`Kind::Paths`].
    Picture(Arc<[u8]>),
    /// Rows with names and values.
    Pairs(Vec<Pair>),
}

/// The text can be a secret, so the output contains only its length.
impl fmt::Debug for Value {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(text) => write!(formatter, "Text({} bytes)", text.len()),
            Self::Choice(id) => write!(formatter, "Choice({id})"),
            Self::Switch(is_on) => write!(formatter, "Switch({is_on})"),
            Self::Number(number) => write!(formatter, "Number({number})"),
            Self::Paths(paths) => write!(formatter, "Paths({paths:?})"),
            Self::Picture(bytes) => write!(formatter, "Picture({} bytes)", bytes.len()),
            Self::Pairs(pairs) => write!(formatter, "Pairs({pairs:?})"),
        }
    }
}

impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Self::Text(text.into())
    }
}

impl From<String> for Value {
    fn from(text: String) -> Self {
        Self::Text(text.into())
    }
}

impl From<Arc<str>> for Value {
    fn from(text: Arc<str>) -> Self {
        Self::Text(text)
    }
}

impl From<&Arc<str>> for Value {
    fn from(text: &Arc<str>) -> Self {
        Self::Text(text.clone())
    }
}

impl From<bool> for Value {
    fn from(is_on: bool) -> Self {
        Self::Switch(is_on)
    }
}

impl From<i64> for Value {
    fn from(number: i64) -> Self {
        Self::Number(number)
    }
}

impl From<Vec<PathBuf>> for Value {
    fn from(paths: Vec<PathBuf>) -> Self {
        Self::Paths(paths)
    }
}

impl From<Arc<[u8]>> for Value {
    fn from(bytes: Arc<[u8]>) -> Self {
        Self::Picture(bytes)
    }
}

impl From<Vec<Pair>> for Value {
    fn from(pairs: Vec<Pair>) -> Self {
        Self::Pairs(pairs)
    }
}

/// A text, or the path of a file.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Content<'a> {
    /// The text in the field.
    Text(&'a str),
    /// The chosen file.
    File(&'a Path),
}

impl fmt::Debug for Content<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(text) => write!(formatter, "Text({} bytes)", text.len()),
            Self::File(path) => write!(formatter, "File({})", path.display()),
        }
    }
}

impl<'a> Content<'a> {
    /// Returns the bytes of the text or of the file. Use the function only for a file
    /// that fits into the memory.
    ///
    /// # Errors
    ///
    /// Returns a problem if the file is longer than `limit`, or if it is not readable.
    pub fn bytes(self, limit: u64) -> Result<Cow<'a, [u8]>, Problem> {
        let path = match self {
            Self::Text(text) => return Ok(Cow::Borrowed(text.as_bytes())),
            Self::File(path) => path,
        };
        let unreadable = |error| Problem::unreadable(path, &error);
        let file = fs::File::open(path).map_err(unreadable)?;
        let mut bytes = Vec::new();
        // The length of the file can change, so the limit applies to the read bytes.
        let read = file.take(limit.saturating_add(1)).read_to_end(&mut bytes);
        if read.map_err(unreadable)? as u64 > limit {
            return Err(Problem::new(format!(
                "{} is larger than {}.",
                format::file_name(path),
                format::bytes(limit)
            ))
            .hint("Choose a smaller file."));
        }
        Ok(Cow::Owned(bytes))
    }

    /// Returns the text. The bytes of a file must be UTF-8.
    ///
    /// # Errors
    ///
    /// Returns a problem if the file is longer than `limit`, is not readable, or
    /// contains other bytes than text.
    pub fn text(self, limit: u64) -> Result<Cow<'a, str>, Problem> {
        match (self, self.bytes(limit)?) {
            (Self::Text(text), _) => Ok(Cow::Borrowed(text)),
            (Self::File(path), bytes) => {
                let text = String::from_utf8(bytes.into_owned()).map_err(|_| {
                    Problem::new(format!("{} is not UTF-8 text.", format::file_name(path)))
                        .hint("Convert the file with the tool Text Encoding first.")
                })?;
                Ok(Cow::Owned(text))
            }
        }
    }
}

/// The mode of a tool and the values of its fields.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Input {
    mode: &'static str,
    values: BTreeMap<&'static str, Value>,
}

impl Input {
    /// Creates an input without values. The mode is empty for a tool without modes.
    pub fn new(mode: &'static str) -> Self {
        Self {
            mode,
            values: BTreeMap::new(),
        }
    }

    /// Returns the identifier of the mode.
    pub fn mode(&self) -> &'static str {
        self.mode
    }

    /// Selects another mode. The values stay.
    pub fn set_mode(&mut self, mode: &'static str) {
        self.mode = mode;
    }

    /// Adds a value.
    #[must_use]
    pub fn with(mut self, id: &'static str, value: impl Into<Value>) -> Self {
        self.set(id, value.into());
        self
    }

    /// Adds a selected choice.
    #[must_use]
    pub fn with_choice(mut self, id: &'static str, choice: &'static str) -> Self {
        self.set(id, Value::Choice(choice));
        self
    }

    /// Changes a value.
    pub fn set(&mut self, id: &'static str, value: Value) {
        self.values.insert(id, value);
    }

    /// Returns a value.
    pub fn value(&self, id: &str) -> Option<&Value> {
        self.values.get(id)
    }

    /// Adds the default of each field without a value. The function also replaces a
    /// choice that the field does not offer, and a number outside the range.
    pub fn complete(&mut self, fields: &[Field]) {
        for field in fields {
            let present = self.values.get(field.id);
            let value = match (&field.kind, present) {
                (Kind::Choice { choices, default }, present) => match present {
                    Some(Value::Choice(id)) if choices.iter().any(|choice| choice.id == *id) => {
                        continue;
                    }
                    _ => Value::Choice(default),
                },
                (Kind::Switch { default }, None) => Value::Switch(*default),
                (Kind::Line, None) if !field.prefill.is_empty() => field.prefill.into(),
                (
                    Kind::Number {
                        default,
                        minimum,
                        maximum,
                    },
                    present,
                ) => match present {
                    Some(Value::Number(number)) => Value::Number(*number.clamp(minimum, maximum)),
                    _ => Value::Number(*default),
                },
                _ => continue,
            };
            self.values.insert(field.id, value);
        }
    }

    /// Returns the first required field without a value.
    pub fn first_missing<'a>(&self, fields: &'a [Field]) -> Option<&'a Field> {
        fields
            .iter()
            .find(|field| field.is_required && self.is_missing(field))
    }

    /// Returns whether a field has no value. Two modes can have a list of files and a text
    /// with the same identifier, and an image is no text.
    fn is_missing(&self, field: &Field) -> bool {
        let takes_pictures = matches!(field.kind, Kind::Paths { .. });
        self.is_empty(field.id) || (self.picture(field.id).is_some() && !takes_pictures)
    }

    /// Returns whether a field has no text, no file, no image, and no row.
    pub fn is_empty(&self, id: &str) -> bool {
        match self.values.get(id) {
            None => true,
            Some(Value::Text(text)) => text.is_empty(),
            Some(Value::Paths(paths)) => paths.is_empty(),
            Some(Value::Picture(bytes)) => bytes.is_empty(),
            Some(Value::Pairs(_)) => self.pairs(id).next().is_none(),
            Some(Value::Choice(_) | Value::Switch(_) | Value::Number(_)) => false,
        }
    }

    /// Returns the text of a field. A field without a text has an empty one.
    pub fn text(&self, id: &str) -> &str {
        match self.values.get(id) {
            Some(Value::Text(text)) => text,
            _ => "",
        }
    }

    /// Returns the text or the file of a field.
    pub fn content(&self, id: &str) -> Content<'_> {
        match self.values.get(id) {
            Some(Value::Paths(paths)) if !paths.is_empty() => Content::File(&paths[0]),
            _ => Content::Text(self.text(id)),
        }
    }

    /// Returns the identifier of the selected choice.
    pub fn choice(&self, id: &str) -> &'static str {
        match self.values.get(id) {
            Some(Value::Choice(choice)) => choice,
            _ => "",
        }
    }

    /// Returns whether a switch is on.
    pub fn is_on(&self, id: &str) -> bool {
        matches!(self.values.get(id), Some(Value::Switch(true)))
    }

    /// Returns a number. A field without a number has zero.
    pub fn number(&self, id: &str) -> i64 {
        match self.values.get(id) {
            Some(Value::Number(number)) => *number,
            _ => 0,
        }
    }

    /// Returns the files and folders of a field.
    pub fn paths(&self, id: &str) -> &[PathBuf] {
        match self.values.get(id) {
            Some(Value::Paths(paths)) => paths,
            _ => &[],
        }
    }

    /// Returns the image of a field with [`Field::or_picture`]. A field with an image has no
    /// files.
    pub fn picture(&self, id: &str) -> Option<&Arc<[u8]>> {
        match self.values.get(id) {
            Some(Value::Picture(bytes)) => Some(bytes),
            _ => None,
        }
    }

    /// Returns the names and the values of the rows that are on and have a name.
    pub fn pairs(&self, id: &str) -> impl Iterator<Item = (&str, &str)> {
        let pairs = match self.values.get(id) {
            Some(Value::Pairs(pairs)) => pairs.as_slice(),
            _ => &[],
        };
        pairs
            .iter()
            .filter(|pair| pair.is_on && !pair.name.trim().is_empty())
            .map(|pair| (pair.name.trim(), pair.value.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Choice, Language, Wants};

    const INDENTS: &[Choice] = &[Choice::new("2", "2 spaces"), Choice::new("tab", "Tab")];

    fn fields() -> Vec<Field> {
        vec![
            Field::content("source", "Source", Language::Json),
            Field::choice("indent", "Indent", INDENTS).preselect("tab"),
            Field::switch("sorted", "Sort the keys", true),
            Field::number("width", "Width", 80, 20, 200),
            Field::pairs("headers", "Headers", &[], &[]),
            Field::paths("folder", "Folder", Wants::Folder).optional(),
            Field::line("separator", "Separator")
                .prefill(", ")
                .optional(),
        ]
    }

    #[test]
    fn a_new_input_gets_the_defaults() {
        let mut input = Input::new("format");
        input.complete(&fields());
        assert_eq!(input.mode(), "format");
        assert_eq!(input.choice("indent"), "tab");
        assert!(input.is_on("sorted"));
        assert_eq!(input.number("width"), 80);
        assert_eq!(input.text("source"), "");
        assert_eq!(input.first_missing(&fields()).unwrap().id, "source");
        let input = input.with("source", "{}");
        assert_eq!(input.first_missing(&fields()), None);
    }

    #[test]
    fn a_prefilled_line_can_become_empty() {
        let mut input = Input::new("");
        input.complete(&fields());
        assert_eq!(input.text("separator"), ", ");
        let mut input = input.with("separator", "");
        input.complete(&fields());
        assert_eq!(input.text("separator"), "");
    }

    #[test]
    fn a_value_outside_the_field_changes_and_other_values_stay() {
        let mut input = Input::new("")
            .with_choice("indent", "4")
            .with("sorted", false)
            .with("width", 1000);
        input.complete(&fields());
        assert_eq!(input.choice("indent"), "tab");
        assert!(!input.is_on("sorted"));
        assert_eq!(input.number("width"), 200);
    }

    #[test]
    fn only_a_row_with_a_name_counts() {
        let off = Pair {
            is_on: false,
            ..Pair::new("Cookie", "a")
        };
        let rows = vec![Pair::new(" Accept ", "*/*"), off, Pair::new("", "b")];
        let input = Input::new("").with("headers", rows);
        let pairs: Vec<_> = input.pairs("headers").collect();
        assert_eq!(pairs, [("Accept", "*/*")]);
        assert!(!input.is_empty("headers"));
        let empty = Input::new("").with("headers", vec![Pair::new("", "b")]);
        assert!(empty.is_empty("headers"));
    }

    #[test]
    fn a_file_is_a_content_up_to_the_limit() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.txt");
        fs::write(&path, "four").unwrap();
        let input = Input::new("").with("source", vec![path.clone()]);
        let content = input.content("source");
        assert_eq!(content, Content::File(&path));
        assert_eq!(content.text(4).unwrap(), "four");
        let problem = content.text(3).unwrap_err();
        assert_eq!(problem.message, "a.txt is larger than 3 bytes.");
        fs::write(&path, [0xFF, 0x00]).unwrap();
        assert_eq!(content.bytes(10).unwrap().as_ref(), [0xFF, 0x00]);
        assert_eq!(
            content.text(10).unwrap_err().message,
            "a.txt is not UTF-8 text."
        );
        fs::remove_file(&path).unwrap();
        assert!(content.bytes(10).is_err());
        let text = Input::new("").with("source", "long text");
        assert_eq!(text.content("source").text(1).unwrap(), "long text");
    }

    #[test]
    fn an_image_is_the_value_of_a_list_of_files() {
        let bytes: Arc<[u8]> = Arc::from(*b"secret");
        let input = Input::new("").with("folder", bytes.clone());
        assert!(!input.is_empty("folder"));
        assert!(Arc::ptr_eq(input.picture("folder").unwrap(), &bytes));
        assert!(input.paths("folder").is_empty());
        assert_eq!(
            format!("{:?}", input.value("folder")),
            "Some(Picture(6 bytes))"
        );
        let files = Field::paths("folder", "Folder", Wants::File).or_picture();
        assert_eq!(input.first_missing(&[files]), None);
        // Another mode can have a text with the same identifier.
        let text = [Field::text("folder", "Folder", Language::Plain)];
        assert_eq!(input.first_missing(&text), Some(&text[0]));
    }

    #[test]
    fn two_inputs_share_a_text() {
        let text: Arc<str> = Arc::from("long");
        let shared = Input::new("").with("source", text.clone());
        let Some(Value::Text(value)) = shared.value("source") else {
            panic!("the value is no text");
        };
        assert!(Arc::ptr_eq(value, &text));
        let borrowed = Input::new("").with("source", &text);
        assert!(
            matches!(borrowed.value("source"), Some(Value::Text(value)) if Arc::ptr_eq(value, &text))
        );
        assert_eq!(shared, Input::new("").with("source", "long".to_owned()));
    }

    #[test]
    fn the_debug_output_contains_no_text() {
        let input = Input::new("")
            .with("password", "hunter2")
            .with("headers", vec![Pair::new("Authorization", "Bearer abc")]);
        let output = format!("{input:?} {:?}", input.content("password"));
        assert!(
            !output.contains("hunter2") && !output.contains("abc"),
            "{output}"
        );
        assert!(output.contains("Text(7 bytes)"), "{output}");
    }
}
