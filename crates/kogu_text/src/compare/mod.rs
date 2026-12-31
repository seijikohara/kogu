//! The tool that shows the differences between two texts.

mod lines;
mod patch;

use std::{
    fs,
    io::Read as _,
    path::Path,
    time::{Duration, Instant},
};

use kogu_tool::{
    Clip, Confidence, Content, Control, Diff, Fact, Field, Group, Info, Input, Language, Problem,
    Recognition, Report, Tone, Tool, format,
};

use crate::outcome::{self, ROWS_LIMIT, sentence_list};
use lines::{End, Line, Options};

static INFO: Info = Info {
    id: "compare",
    name: "Compare Texts",
    summary: "Show the differences between two texts",
    group: Group::Text,
    keywords: &["diff", "difference", "patch", "changes", "merge", "unified"],
    icon: "git-compare",
    contacts: None,
};

/// The time for the best comparison. After the time, the tool continues with a coarse
/// comparison, so the result appears in less than a second.
const TIME_LIMIT: Duration = Duration::from_millis(700);
/// The part of a file that the start page examines, in bytes.
const RECOGNIZED_START: u64 = 65_536;
/// The name in a patch for a text that is not a file.
const PATCH_NAME: &str = "text.txt";

/// Shows the differences between two texts.
#[derive(Debug)]
pub struct Compare;

impl Tool for Compare {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn fields(&self, _: &Input) -> Vec<Field> {
        vec![
            Field::content("source", "First text", Language::Plain)
                .hint("Type the old text, or drop a file"),
            Field::content("other", "Second text", Language::Plain)
                .hint("Type the new text, or drop a file"),
            Field::switch("ignores_spaces", "Ignore spaces", false),
            Field::switch("ignores_case", "Ignore case", false),
            Field::switch("ignores_blank_lines", "Ignore blank lines", false),
        ]
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        let options = Options {
            ignores_spaces: input.is_on("ignores_spaces"),
            ignores_case: input.is_on("ignores_case"),
            ignores_blank_lines: input.is_on("ignores_blank_lines"),
        };
        let first = outcome::read(input, "source")?;
        let second = outcome::read(input, "other")?;
        if first == second {
            return Ok(Report::new().note(Tone::Good, "The texts are equal."));
        }
        let name = patch_name(input.content("source"));
        let deadline = Instant::now() + TIME_LIMIT;
        report(&first, &second, options, &name, deadline, control)
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Paths([first, second]) = clip else {
            return None;
        };
        if !is_text(first) || !is_text(second) {
            return None;
        }
        let input = Input::new("")
            .with("source", vec![first.clone()])
            .with("other", vec![second.clone()]);
        let description = "Two text files";
        Some(Recognition::new(Confidence::Possible, description, input))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        let first = "\
[server]
host = \"192.0.2.10\"
port = 8080
workers = 4

[log]
level = \"debug\"
file = \"/var/log/app.log\"
";
        let second = "\
[server]
host = \"app.example.com\"
port = 8080
workers = 16
timeout = 30

[log]
level = \"info\"
";
        let input = Input::new(mode);
        Some(input.with("source", first).with("other", second))
    }
}

/// Returns the name of the changed file in a patch.
fn patch_name(content: Content<'_>) -> String {
    let name = match content {
        Content::File(path) => format::file_name(path),
        Content::Text(_) => String::new(),
    };
    // A name with one of the characters needs quotes, and `patch` cannot read them.
    let is_safe = |c: char| !c.is_control() && !matches!(c, '"' | '\\' | '/');
    if !name.is_empty() && name.chars().all(is_safe) {
        name
    } else {
        PATCH_NAME.to_owned()
    }
}

/// Returns whether the start of a file is UTF-8 text.
fn is_text(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let Ok(file) = fs::File::open(path) else {
        return false;
    };
    let mut start = Vec::new();
    if file.take(RECOGNIZED_START).read_to_end(&mut start).is_err() || start.contains(&0) {
        return false;
    }
    match std::str::from_utf8(&start) {
        Ok(_) => true,
        // The start can end inside a character.
        Err(error) => error.error_len().is_none(),
    }
}

fn report(
    first: &str,
    second: &str,
    options: Options,
    name: &str,
    deadline: Instant,
    control: &Control,
) -> Result<Report, Problem> {
    let (first, first_mark) = outcome::split_mark(first);
    let (second, second_mark) = outcome::split_mark(second);
    let left = lines::split(first);
    let right = lines::split(second);
    let comparison = lines::compare(&left, &right, options, deadline, control)?;
    let mut rows = comparison.rows;

    let (mut added, mut removed, mut changed, mut equal, mut places) = (0, 0, 0, 0, 0);
    let mut was_equal = true;
    for row in &rows {
        let count = match (&row.left, &row.right) {
            _ if row.is_equal => &mut equal,
            (Some(_), Some(_)) => &mut changed,
            (Some(_), None) => &mut removed,
            _ => &mut added,
        };
        *count += 1;
        places += usize::from(was_equal && !row.is_equal);
        was_equal = row.is_equal;
    }

    let mut report = Report::new();
    let ignored = ignored(options);
    let same_texts = || {
        let texts = left.iter().map(|line| line.text);
        texts.eq(right.iter().map(|line| line.text))
    };
    let ends = end_notes(&left, &right, first_mark, second_mark);
    report = if places > 0 {
        let places = format::count(places, "place");
        report.note(Tone::Plain, format!("The texts differ in {places}."))
    } else if same_texts() {
        let text = "The lines of the texts are equal, but not all bytes.";
        report.note(Tone::Caution, text)
    } else {
        let text = format!("The texts are equal if the comparison ignores {ignored}.");
        report.note(Tone::Good, text)
    };
    for note in ends {
        report = report.note(Tone::Caution, note);
    }
    if comparison.is_coarse {
        report = report.note(
            Tone::Caution,
            "The texts are too different for a complete comparison. Some equal lines can appear \
             as changes.",
        );
    }
    let patch = {
        let marks = (first_mark, second_mark);
        patch::unified(&rows, &left, &right, options, marks, name)
    };
    if places > 0 {
        let number = |count: usize| format::number(count as u64);
        if rows.len() > ROWS_LIMIT {
            rows.truncate(ROWS_LIMIT);
            let limit = number(ROWS_LIMIT);
            let text = format!("The comparison shows only the first {limit} rows.");
            report = report.note(Tone::Caution, text);
        }
        report.push(Diff {
            left: "First text".to_owned(),
            right: "Second text".to_owned(),
            rows,
        });
        report = report.facts(
            "Lines",
            vec![
                Fact::new("Added", number(added)),
                Fact::new("Removed", number(removed)),
                Fact::new("Changed", number(changed)),
                Fact::new("Equal", number(equal)),
            ],
        );
    }
    if !patch.is_empty() {
        outcome::push_text(&mut report, "Patch", patch, Language::Diff, "changes");
    }
    Ok(report)
}

/// Returns the names of the ignored differences for a sentence.
fn ignored(options: Options) -> String {
    let names = [
        (options.ignores_spaces, "spaces"),
        (options.ignores_case, "case"),
        (options.ignores_blank_lines, "blank lines"),
    ];
    let names: Vec<_> = names
        .iter()
        .filter_map(|(is_on, name)| is_on.then_some(*name))
        .collect();
    sentence_list(&names)
}

/// Returns sentences about differences that a list of lines does not show.
fn end_notes(
    left: &[Line<'_>],
    right: &[Line<'_>],
    left_mark: bool,
    right_mark: bool,
) -> Vec<String> {
    let mut notes = Vec::new();
    let names = (end_names(left), end_names(right));
    if let (Some(left), Some(right)) = names
        && left != right
    {
        notes.push(format!(
            "The first text has the line ends {left}, and the second text has {right}."
        ));
    }
    let is_open = |lines: &[Line<'_>]| lines.last().is_some_and(|line| line.end == End::None);
    let only = |is_first: bool| if is_first { "first" } else { "second" };
    if !left.is_empty() && !right.is_empty() && is_open(left) != is_open(right) {
        let only = only(!is_open(left));
        notes.push(format!("Only the {only} text ends with a line end."));
    }
    if left_mark != right_mark {
        let only = only(left_mark);
        notes.push(format!(
            "Only the {only} text starts with a byte order mark."
        ));
    }
    notes
}

/// Returns the types of the line ends, or `None` for a text without a line end.
fn end_names(lines: &[Line<'_>]) -> Option<&'static str> {
    let has = |end: End| lines.iter().any(|line| line.end == end);
    match (has(End::Lf), has(End::CrLf)) {
        (true, true) => Some("LF and CRLF"),
        (true, false) => Some("LF"),
        (false, true) => Some("CRLF"),
        (false, false) => None,
    }
}

#[cfg(test)]
mod tests;
