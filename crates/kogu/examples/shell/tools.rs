//! Invented tools for the tests and for the pictures.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use kogu_tool::{
    Choice, Clip, Confidence, Control, Fact, Field, FileEntry, FileGroup, Files, Group, Info,
    Input, Language, Problem, Recognition, Report, Text, Tone, Tool, Trigger, Wants,
};

/// Returns one tool for each trigger and for each arrangement of the page.
pub fn all() -> Vec<Box<dyn Tool>> {
    vec![
        Box::new(Letters),
        Box::new(Compare),
        Box::new(Dice::default()),
        Box::new(Lookup),
        Box::new(Copies),
    ]
}

/// Changes a text. The tool has one large field, two modes, and all kinds of failures.
struct Letters;

const MODES: &[Choice] = &[
    Choice::new("upper", "Upper case"),
    Choice::new("lower", "Lower case"),
];
const UPPER_STYLES: &[Choice] = &[
    Choice::new("all", "All letters"),
    Choice::new("first", "First letter"),
];
const LOWER_STYLES: &[Choice] = &[
    Choice::new("detect", "Detect"),
    Choice::new("all", "All letters"),
];

impl Tool for Letters {
    fn info(&self) -> &'static Info {
        &Info {
            id: "letters",
            name: "Letter case",
            summary: "Change the case of the letters",
            group: Group::Text,
            keywords: &["upper", "lower"],
            icon: "text-wrap",
            contacts: None,
        }
    }

    fn modes(&self) -> &'static [Choice] {
        MODES
    }

    fn fields(&self, input: &Input) -> Vec<Field> {
        let styles = if input.mode() == "upper" {
            UPPER_STYLES
        } else {
            LOWER_STYLES
        };
        vec![
            Field::choice("style", "Style", styles),
            Field::text("source", "Text", Language::Plain).hint("Type or paste a text"),
        ]
    }

    /// Fails for an exclamation mark and for a question mark, and panics for `panic`.
    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        control.check()?;
        let source = input.text("source");
        assert_ne!(source, "panic", "the tool is wrong");
        if let Some(place) = source.find('!') {
            return Err(Problem::new("The text has an exclamation mark.")
                .hint("Remove the exclamation mark.")
                .in_field("source")
                .at(place..place + 1));
        }
        if source.contains('?') {
            return Err(Problem::new("The text has a question mark.")
                .hint("Remove the question mark.")
                .in_field("source"));
        }
        let text = if input.mode() == "upper" {
            source.to_uppercase()
        } else {
            source.to_lowercase()
        };
        Ok(Report::new().with(Text::new("Result", text, Language::Plain, "letters")))
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Text(text) = clip else { return None };
        let input = Input::new("upper").with("source", text);
        Some(Recognition::new(Confidence::Possible, "A text", input))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        let source = "The folding ruler has ten parts.\nEach part has 20 cm.";
        Some(Input::new(mode).with("source", source))
    }
}

/// Has two large fields.
struct Compare;

impl Tool for Compare {
    fn info(&self) -> &'static Info {
        &Info {
            id: "compare",
            name: "Text comparison",
            summary: "Compare two texts",
            group: Group::Text,
            keywords: &["diff"],
            icon: "layers",
            contacts: None,
        }
    }

    fn fields(&self, _: &Input) -> Vec<Field> {
        vec![
            Field::text("left", "Before", Language::Plain),
            Field::text("right", "After", Language::Plain),
        ]
    }

    fn run(&self, input: &Input, _: &Control) -> Result<Report, Problem> {
        Ok(if input.text("left") == input.text("right") {
            Report::new().note(Tone::Good, "Both texts are equal.")
        } else {
            Report::new().note(Tone::Caution, "The texts are different.")
        })
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        let input = Input::new(mode).with("left", "one\ntwo\nthree");
        Some(input.with("right", "one\n2\nthree"))
    }
}

/// Has no large field, and has a new result after each click.
#[derive(Default)]
struct Dice {
    runs: AtomicU64,
}

impl Tool for Dice {
    fn info(&self) -> &'static Info {
        &Info {
            id: "dice",
            name: "Dice",
            summary: "Throw dice",
            group: Group::Numbers,
            keywords: &["random"],
            icon: "sparkles",
            contacts: None,
        }
    }

    fn fields(&self, _: &Input) -> Vec<Field> {
        vec![
            Field::number("count", "Dice", 2, 1, 10),
            Field::line("name", "Name").optional(),
        ]
    }

    fn trigger(&self, _: &Input) -> Trigger {
        Trigger::Again { label: "Throw" }
    }

    fn run(&self, input: &Input, _: &Control) -> Result<Report, Problem> {
        let run = self.runs.fetch_add(1, Ordering::Relaxed) + 1;
        let facts = vec![
            Fact::new("Throw", run.to_string()),
            Fact::new("Dice", input.number("count").to_string()),
        ];
        Ok(Report::new().facts("Result", facts))
    }
}

/// Runs only after a click.
struct Lookup;

impl Tool for Lookup {
    fn info(&self) -> &'static Info {
        &Info {
            id: "lookup",
            name: "Name lookup",
            summary: "Find the address of a name",
            group: Group::Network,
            keywords: &["dns"],
            icon: "globe",
            contacts: Some("Contacts the DNS server of this Mac."),
        }
    }

    fn fields(&self, _: &Input) -> Vec<Field> {
        vec![Field::line("name", "Name").hint("example.com")]
    }

    fn trigger(&self, _: &Input) -> Trigger {
        Trigger::Request { label: "Look up" }
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        control.check()?;
        let facts = vec![
            Fact::new("Name", input.text("name")),
            Fact::new("Address", "192.0.2.1"),
        ];
        Ok(Report::new().facts("Result", facts))
    }

    fn receive(&self, text: &Arc<str>) -> Option<Input> {
        (!text.contains(' ')).then(|| Input::new("").with("name", text))
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Text(text) = clip else { return None };
        let input = Input::new("").with("name", text);
        let is_name = text.contains('.') && !text.contains(char::is_whitespace);
        is_name.then(|| Recognition::new(Confidence::Likely, "A domain name", input))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        Some(Input::new(mode).with("name", "example.com"))
    }
}

/// Lists files that the user can move to the Trash.
struct Copies;

impl Tool for Copies {
    fn info(&self) -> &'static Info {
        &Info {
            id: "copies",
            name: "Copies",
            summary: "Find files with the same content",
            group: Group::Files,
            keywords: &["duplicate"],
            icon: "copy",
            contacts: None,
        }
    }

    fn fields(&self, _: &Input) -> Vec<Field> {
        vec![Field::paths("files", "Files", Wants::Files)]
    }

    /// Returns all files that still exist.
    fn run(&self, input: &Input, _: &Control) -> Result<Report, Problem> {
        let files = input.paths("files").iter().filter(|path| path.exists());
        let entry = |path: &PathBuf| FileEntry {
            path: path.clone(),
            detail: String::new(),
            is_selected: false,
        };
        let group = FileGroup {
            title: "Copies".to_owned(),
            detail: String::new(),
            files: files.map(entry).collect(),
        };
        Ok(Report::new().with(Files {
            title: "Files".to_owned(),
            groups: vec![group],
        }))
    }

    /// Keeps the files whose names start with `keep`.
    fn check_removal(
        &self,
        _: &Input,
        paths: &[PathBuf],
        control: &Control,
    ) -> Result<HashMap<PathBuf, PathBuf>, Problem> {
        control.check()?;
        let must_stay = |path: &PathBuf| {
            let name = Path::file_name(path).unwrap_or_default();
            name.to_string_lossy().starts_with("keep")
        };
        if paths.iter().any(must_stay) {
            return Err(Problem::new("A file changed.").hint("Search for the copies again."));
        }
        Ok(HashMap::new())
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Paths(paths) = clip else {
            return None;
        };
        let input = Input::new("").with("files", paths.to_vec());
        Some(Recognition::new(Confidence::Likely, "Some files", input))
    }
}
