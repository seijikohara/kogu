//! Checks that each crate with tools runs in its tests.
//!
//! [`run`] runs a tool as the window does. [`check`] tests the rules that apply to all
//! tools.

use std::{collections::BTreeSet, path::PathBuf, sync::Arc};

use crate::{
    Clip, Control, Field, Input, Kind, Problem, Recognition, Report, Tool, Trigger, Value,
};

/// A PNG with one black pixel.
const PNG: &[u8] =
    b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\0\0\0\0:~\x9bU\0\0\0\nIDAT\
    x\x9cc`\0\0\0\x02\0\x01H\xaf\xa4q\0\0\0\0IEND\xaeB`\x82";

/// Texts that no tool may treat as a certain value, and that must not stop the app.
const ODD_TEXTS: &[&str] = &[
    " ",
    "\0",
    "\u{feff}",
    "a",
    "値",
    "👩‍👩‍👧‍👦",
    "{",
    "[1,",
    "<a",
    "---",
    "-----BEGIN",
    "..",
    "://",
    "%",
    "%zz",
    "==",
    "\\u12",
    "-",
    "1e999",
    "99999999999999999999999999",
    "a\r\nb\r\n",
    "\u{202e}abc",
];

/// Runs a tool as the window does: adds the default values, and requires a value for each
/// required field.
///
/// # Errors
///
/// Returns the problem of the tool.
///
/// # Panics
///
/// Panics if a required field has no value.
pub fn run(tool: &dyn Tool, input: Input) -> Result<Report, Problem> {
    let input = complete(tool, input);
    let fields = tool.fields(&input);
    let missing = input.first_missing(&fields).map(|field| field.id);
    assert_eq!(missing, None, "{}", tool.info().name);
    tool.run(&input, &Control::default())
}

/// Adds the default values. A default can add another field, so the function repeats the
/// step.
pub fn complete(tool: &dyn Tool, mut input: Input) -> Input {
    for _ in 0..4 {
        let fields = tool.fields(&input);
        input.complete(&fields);
    }
    input
}

/// Tests the rules that apply to all tools.
///
/// - The texts of the description follow the rules of [`crate::Info`].
/// - Each mode has fields with different identifiers and with a label.
/// - Each example runs without a problem if the tool only calculates.
/// - Odd texts do not stop the app.
/// - A text from another tool stays shared, because it can have several megabytes.
/// - The input for an image follows the rules of [`check_recognition`].
///
/// # Panics
///
/// Panics if a tool breaks a rule.
pub fn check(tools: &[Box<dyn Tool>]) {
    let ids: BTreeSet<_> = tools.iter().map(|tool| tool.info().id).collect();
    assert_eq!(ids.len(), tools.len(), "two tools have the same identifier");
    for tool in tools {
        check_description(tool.as_ref());
        let modes: Vec<_> = match tool.modes() {
            [] => vec![""],
            modes => modes.iter().map(|mode| mode.id).collect(),
        };
        for mode in modes {
            let input = complete(tool.as_ref(), Input::new(mode));
            check_fields(tool.as_ref(), &tool.fields(&input));
            check_example(tool.as_ref(), mode);
            check_odd_texts(tool.as_ref(), &input);
        }
        for text in ODD_TEXTS {
            let _ = tool.recognize(Clip::Text(text));
            check_received(tool.as_ref(), &Arc::from(*text));
        }
        let _ = tool.recognize(Clip::Paths(&[PathBuf::from("/missing/file.txt")]));
        let _ = tool.recognize(Clip::Picture(&Arc::from(*b"no picture")));
        if let Some(recognition) = tool.recognize(Clip::Picture(&Arc::from(PNG))) {
            check_recognition(tool.as_ref(), &recognition);
        }
    }
}

/// Tests that a tool shows the image that it puts into its input. A tool that knows only
/// some images needs the check for one of them.
///
/// # Panics
///
/// Panics if the image is in a field that does not take one.
pub fn check_recognition(tool: &dyn Tool, recognition: &Recognition) {
    let input = complete(tool, recognition.input.clone());
    for field in tool.fields(&input) {
        let is_picture = matches!(input.value(field.id), Some(Value::Picture(_)));
        let takes_pictures = matches!(
            field.kind,
            Kind::Paths {
                or_picture: true,
                ..
            }
        );
        let name = tool.info().name;
        assert!(
            !is_picture || takes_pictures,
            "{name}: {} takes no image",
            field.id
        );
    }
}

/// Tests that a tool copies no text. A tool can change the text or refuse it.
fn check_received(tool: &dyn Tool, text: &Arc<str>) {
    let Some(input) = tool.receive(text) else {
        return;
    };
    for field in tool.fields(&input) {
        if let Some(Value::Text(value)) = input.value(field.id) {
            assert!(
                value != text || Arc::ptr_eq(value, text),
                "{}: {} has a copy of the text",
                tool.info().name,
                field.id
            );
        }
    }
}

fn check_description(tool: &dyn Tool) {
    let info = tool.info();
    let name = info.name;
    assert!(!info.id.is_empty() && !name.is_empty() && !info.icon.is_empty());
    let is_id = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    assert!(info.id.chars().all(is_id), "{name}: {}", info.id);
    let first = info.summary.chars().next();
    assert!(first.is_some_and(char::is_uppercase), "{name}: the summary");
    assert!(!info.summary.ends_with('.'), "{name}: the summary");
    for word in info.keywords {
        assert_eq!(*word, word.to_lowercase(), "{name}: the keywords");
    }
    if let Some(contacts) = info.contacts {
        assert!(contacts.ends_with('.'), "{name}: the contacts");
    }
}

fn check_fields(tool: &dyn Tool, fields: &[Field]) {
    let name = tool.info().name;
    assert!(!fields.is_empty(), "{name} has no field");
    let ids: BTreeSet<_> = fields.iter().map(|field| field.id).collect();
    assert_eq!(ids.len(), fields.len(), "{name}: two fields are equal");
    for field in fields {
        assert!(!field.label.is_empty(), "{name}: {} has no label", field.id);
        let help = field.help;
        assert!(help.is_empty() || help.ends_with('.'), "{name}: {help}");
        let is_line = matches!(field.kind, Kind::Line);
        assert!(
            is_line || (field.suggestions.is_empty() && field.prefill.is_empty()),
            "{name}: {}",
            field.id
        );
        match &field.kind {
            Kind::Choice { choices, default } => {
                assert!(
                    choices.iter().any(|choice| choice.id == *default),
                    "{name}: {} has no default",
                    field.id
                );
            }
            Kind::Number {
                default,
                minimum,
                maximum,
            } => assert!(
                (minimum..=maximum).contains(&default),
                "{name}: {}",
                field.id
            ),
            _ => {}
        }
    }
}

fn check_example(tool: &dyn Tool, mode: &'static str) {
    let name = tool.info().name;
    let Some(input) = tool.example(mode) else {
        return;
    };
    assert_eq!(input.mode(), mode, "{name}: the example has another mode");
    let input = complete(tool, input);
    let fields = tool.fields(&input);
    let missing = input.first_missing(&fields).map(|field| field.id);
    assert_eq!(missing, None, "{name}: the example is not complete");
    if matches!(tool.trigger(&input), Trigger::Live | Trigger::Again { .. }) {
        let result = tool.run(&input, &Control::default());
        let parts = result.as_ref().map(|report| report.parts.len());
        assert!(parts.is_ok_and(|parts| parts > 0), "{name}: {result:?}");
    }
}

/// Fills each text of the form with odd texts. Only a tool that calculates runs.
fn check_odd_texts(tool: &dyn Tool, input: &Input) {
    for text in ODD_TEXTS {
        let mut input = input.clone();
        for field in tool.fields(&input) {
            if matches!(
                field.kind,
                Kind::Text { .. } | Kind::Content { .. } | Kind::Line | Kind::Secret
            ) {
                input = input.with(field.id, *text);
            }
        }
        let input = complete(tool, input);
        let is_complete = input.first_missing(&tool.fields(&input)).is_none();
        if is_complete && matches!(tool.trigger(&input), Trigger::Live | Trigger::Again { .. }) {
            let _ = tool.run(&input, &Control::default());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Choice, Confidence, Group, Info, Language, Text, Wants};

    /// A tool that changes the letters of a text.
    struct Letters {
        info: &'static Info,
    }

    static LETTERS: Info = Info {
        id: "letters",
        name: "Letters",
        summary: "Change the letters of a text",
        group: Group::Text,
        keywords: &["uppercase"],
        icon: "type",
        contacts: None,
    };
    static WRONG: Info = Info {
        summary: "Change the letters of a text.",
        ..LETTERS
    };
    const CASES: &[Choice] = &[
        Choice::new("upper", "Uppercase"),
        Choice::new("lower", "Lowercase"),
    ];

    impl Tool for Letters {
        fn info(&self) -> &'static Info {
            self.info
        }

        fn fields(&self, _: &Input) -> Vec<Field> {
            vec![
                Field::text("source", "Text", Language::Plain),
                Field::choice("case", "Case", CASES),
            ]
        }

        fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
            control.check()?;
            let text = input.text("source");
            let text = match input.choice("case") {
                "upper" => text.to_uppercase(),
                _ => text.to_lowercase(),
            };
            Ok(Report::new().with(Text::new("Result", text, Language::Plain, "letters")))
        }

        fn example(&self, mode: &'static str) -> Option<Input> {
            Some(Input::new(mode).with("source", "Kogu"))
        }
    }

    /// A tool for images.
    struct Pictures {
        source: Field,
    }

    impl Tool for Pictures {
        fn info(&self) -> &'static Info {
            &LETTERS
        }

        fn fields(&self, _: &Input) -> Vec<Field> {
            vec![self.source.clone()]
        }

        fn run(&self, _: &Input, _: &Control) -> Result<Report, Problem> {
            Ok(Report::new())
        }

        fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
            let Clip::Picture(content) = clip else {
                return None;
            };
            let input = Input::new("").with("source", content.clone());
            Some(Recognition::new(Confidence::Likely, "An image", input))
        }
    }

    #[test]
    fn a_marked_field_takes_an_image() {
        let source = Field::paths("source", "Image", Wants::File).or_picture();
        check(&[Box::new(Pictures { source })]);
    }

    #[test]
    #[should_panic(expected = "source takes no image")]
    fn an_image_in_another_field_fails() {
        let source = Field::paths("source", "Image", Wants::File);
        check(&[Box::new(Pictures { source })]);
    }

    /// A tool that copies a received text.
    struct Copies(Letters);

    impl Tool for Copies {
        fn info(&self) -> &'static Info {
            self.0.info()
        }

        fn fields(&self, input: &Input) -> Vec<Field> {
            self.0.fields(input)
        }

        fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
            self.0.run(input, control)
        }

        fn receive(&self, text: &Arc<str>) -> Option<Input> {
            Some(Input::new("").with("source", &**text))
        }
    }

    #[test]
    #[should_panic(expected = "source has a copy of the text")]
    fn a_copy_of_a_received_text_fails() {
        check(&[Box::new(Copies(Letters { info: &LETTERS }))]);
    }

    #[test]
    fn a_tool_runs_with_its_defaults() {
        let tool = Letters { info: &LETTERS };
        let report = run(&tool, Input::new("").with("source", "abc")).unwrap();
        assert_eq!(report.first_text(), "ABC");
        let text = Arc::from("abc");
        let received = tool.receive(&text).unwrap();
        let value = received.value("source");
        assert!(
            matches!(value, Some(Value::Text(value)) if Arc::ptr_eq(value, &text)),
            "the tool copies the text"
        );
        check(&[Box::new(tool)]);
    }

    #[test]
    #[should_panic(expected = "the summary")]
    fn a_wrong_description_fails() {
        check(&[Box::new(Letters { info: &WRONG })]);
    }

    #[test]
    #[should_panic(expected = "the same identifier")]
    fn two_equal_tools_fail() {
        check(&[
            Box::new(Letters { info: &LETTERS }),
            Box::new(Letters { info: &LETTERS }),
        ]);
    }
}
