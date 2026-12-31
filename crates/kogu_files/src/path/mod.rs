//! The tool that converts paths.

mod form;
#[cfg(test)]
mod tests;

use std::{
    fs,
    path::{Path, PathBuf},
};

use kogu_tool::{
    Cell, Clip, Column, Confidence, Control, Fact, Field, Group, Info, Input, Language, Problem,
    Recognition, Report, Table, Tone, Tool, format,
};

use crate::disk;
use form::{Form, Root};

static INFO: Info = Info {
    id: "path",
    name: "Path",
    summary: "Convert and take apart file paths",
    group: Group::Files,
    keywords: &[
        "file path",
        "relative path",
        "file url",
        "wsl",
        "windows path",
        "quote",
    ],
    icon: "route",
    contacts: None,
};

/// The highest number of paths in the table.
const ROWS_SHOWN: usize = 100_000;
/// The highest number of paths that the tool looks for on the disk. The tool runs after
/// each change of the text.
const FILES_CHECKED: usize = 1000;
/// The longest path that the start page recognizes, in bytes.
const RECOGNIZED_LENGTH: usize = 4096;

/// Converts paths.
#[derive(Debug)]
pub struct PathTool {
    /// The folder of the user.
    home: Option<PathBuf>,
}

impl Default for PathTool {
    fn default() -> Self {
        Self {
            home: std::env::home_dir(),
        }
    }
}

impl Tool for PathTool {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn fields(&self, _: &Input) -> Vec<Field> {
        vec![
            Field::text("source", "Paths", Language::Plain).hint("Type one path in each line"),
            Field::line("base", "Relative to")
                .hint("~/Projects")
                .optional(),
        ]
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        let home = self.home.as_deref();
        let base = input.text("base").trim();
        let base = (!base.is_empty()).then(|| Form::read(base, home));
        if base.as_ref().is_some_and(|base| !base.is_complete()) {
            return Err(Problem::new("The base is not a complete path.")
                .hint("Start the path with /, ~, or a drive such as C:\\.")
                .in_field("base"));
        }
        let lines = input.text("source").lines().map(str::trim);
        let lines: Vec<_> = lines.filter(|line| !line.is_empty()).collect();
        let entries = lines.iter().take(ROWS_SHOWN);
        let entries = entries.map(|line| Entry::new(line, base.as_ref(), home));
        match lines.as_slice() {
            [] => Err(Problem::new("The text contains no path.")
                .hint("Type one path in each line.")
                .in_field("source")),
            [_] => {
                let facts = entries.flat_map(|entry| entry.facts(home)).collect();
                Ok(Report::new().facts("Path", facts))
            }
            _ => {
                let has_files = lines.len() <= FILES_CHECKED;
                let mut rows = Vec::new();
                for entry in entries {
                    control.check()?;
                    rows.push(entry.row(base.is_some(), has_files));
                }
                Ok(table(rows, lines.len(), base.is_some(), has_files))
            }
        }
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Text(text) = clip else {
            return None;
        };
        if text.len() > RECOGNIZED_LENGTH || text.contains(['\n', '\r', '\0']) {
            return None;
        }
        let is_name = |rest: &str| {
            let first = rest.chars().next();
            first.is_some_and(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-'))
        };
        let has_drive = || {
            let rest = text.strip_prefix(|c: char| c.is_ascii_alphabetic());
            rest.and_then(|rest| rest.strip_prefix(":\\"))
                .is_some_and(is_name)
        };
        let (confidence, description) = if form::strip_scheme(text).is_some() {
            (Confidence::Likely, "URL of a file")
        } else if text.strip_prefix("~/").is_some_and(is_name) {
            (Confidence::Possible, "Path in your home folder")
        } else if text.strip_prefix('/').is_some_and(is_name) {
            (Confidence::Possible, "Path of a file or a folder")
        } else if has_drive() {
            (Confidence::Possible, "Path of Windows")
        } else {
            return None;
        };
        let input = Input::new("").with("source", text);
        Some(Recognition::new(confidence, description, input))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        let input = Input::new(mode)
            .with("source", "/Users/ada/Projects/../Notes/It's a plan.md")
            .with("base", "/Users/ada/Projects");
        Some(input)
    }
}

/// A line of the text.
struct Entry {
    /// The path of the line.
    form: Form,
    /// The path from the start of the disk, if the tool knows it.
    complete: Option<Form>,
    relative: Option<String>,
    /// Whether the line starts with `~`.
    has_home: bool,
}

impl Entry {
    fn new(line: &str, base: Option<&Form>, home: Option<&Path>) -> Self {
        let form = Form::read(line, home);
        let complete = if form.is_complete() {
            Some(form.clone())
        } else {
            base.filter(|base| base.is_windows == form.is_windows)
                .map(|base| form.below(base))
        };
        let relative = base.and_then(|base| complete.as_ref()?.relative_to(base));
        Self {
            has_home: line == "~" || line.starts_with("~/"),
            form,
            complete,
            relative,
        }
    }

    fn facts(&self, home: Option<&Path>) -> Vec<Fact> {
        let form = &self.form;
        let mut facts = vec![Fact::new("Short form", form.text())];
        let mut add = |name: &str, value: Option<String>| {
            facts.extend(value.map(|value| Fact::new(name, value)));
        };
        if !form.is_complete() {
            add("Complete path", self.complete.as_ref().map(Form::text));
        }
        add("Folder", form.folder().map(|folder| folder.text()));
        add("Name", form.name().map(str::to_owned));
        add("Extension", form.extension().map(str::to_owned));
        add("Relative form", self.relative.clone());
        let home = home.and_then(|home| in_home(self.complete.as_ref()?, home));
        add("With the home folder", home.clone());
        if form.is_windows {
            add("For PowerShell", Some(quote_for_powershell(&form.text())));
        } else {
            let home = home.filter(|_| self.has_home);
            add("For the shell", Some(self.shell(home.as_deref())));
        }
        add("File URL", self.complete.as_ref().and_then(Form::url));
        let other = match form.root {
            Root::Drive(_) => "For WSL",
            _ if form.is_windows => "For Unix",
            _ => "For Windows",
        };
        add(other, form.other_system());
        add("On the disk", self.on_disk());
        facts
    }

    /// Returns the path as one word of a command. The shell must see the character `~`
    /// without quotes.
    fn shell(&self, home: Option<&str>) -> String {
        match home {
            Some("~") => "~".to_owned(),
            Some(home) => format!("~/{}", quote_for_shell(home.trim_start_matches("~/"))),
            None => quote_for_shell(&self.form.text()),
        }
    }

    fn on_disk(&self) -> Option<String> {
        let complete = self.complete.as_ref().filter(|form| !form.is_windows)?;
        let Ok(metadata) = fs::symlink_metadata(complete.text()) else {
            return Some("Does not exist".to_owned());
        };
        Some(if metadata.is_symlink() {
            "Symbolic link".to_owned()
        } else if metadata.is_dir() {
            "Folder".to_owned()
        } else if disk::is_cloud_only(&metadata) {
            format!("File not on this Mac, {}", format::bytes(metadata.len()))
        } else if metadata.is_file() {
            format!("File, {}", format::bytes(metadata.len()))
        } else {
            "Device or pipe".to_owned()
        })
    }

    fn row(&self, has_base: bool, has_files: bool) -> Vec<Cell> {
        let form = &self.form;
        let text = |text: Option<String>| Cell::from(text.unwrap_or_default());
        let command = if form.is_windows {
            quote_for_powershell(&form.text())
        } else {
            quote_for_shell(&form.text())
        };
        let mut row = vec![
            Cell::from(form.text()),
            text(form.folder().map(|folder| folder.text())),
            text(form.name().map(str::to_owned)),
            text(form.extension().map(str::to_owned)),
        ];
        if has_base {
            row.push(text(self.relative.clone()));
        }
        row.push(Cell::from(command));
        row.push(text(self.complete.as_ref().and_then(Form::url)));
        row.push(text(form.other_system()));
        if has_files {
            row.push(text(self.on_disk()));
        }
        row
    }
}

fn table(rows: Vec<Vec<Cell>>, lines: usize, has_base: bool, has_files: bool) -> Report {
    let mut columns = vec![
        Column::code("Path"),
        Column::code("Folder"),
        Column::code("Name"),
        Column::code("Extension"),
    ];
    if has_base {
        columns.push(Column::code("Relative form"));
    }
    columns.push(Column::code("For a command"));
    columns.push(Column::code("File URL"));
    columns.push(Column::code("For the other system"));
    if has_files {
        columns.push(Column::new("On the disk"));
    }
    let mut report = Report::new();
    if rows.len() < lines {
        let shown = format::number(rows.len() as u64);
        let text = format!(
            "The table has the first {shown} of {}.",
            format::count(lines, "path")
        );
        report = report.note(Tone::Caution, text);
    }
    if !has_files {
        let limit = format::number(FILES_CHECKED as u64);
        let text = format!("Kogu looks for the files on the disk for up to {limit} paths.");
        report = report.note(Tone::Plain, text);
    }
    report.with(Table {
        title: "Paths".to_owned(),
        columns,
        rows,
    })
}

/// Returns a path below the home folder with the character `~`.
fn in_home(form: &Form, home: &Path) -> Option<String> {
    let home = Form::read(home.to_str()?, None);
    if home.parts.is_empty() || form.root != home.root || !form.parts.starts_with(&home.parts) {
        return None;
    }
    let mut text = "~".to_owned();
    for part in &form.parts[home.parts.len()..] {
        text.push('/');
        text.push_str(part);
    }
    Some(text)
}

/// Returns a text as one word for `sh`, `bash`, and `zsh`.
fn quote_for_shell(text: &str) -> String {
    let is_safe = |c: char| c.is_ascii_alphanumeric() || "@%+=:,./-_".contains(c);
    if !text.is_empty() && text.chars().all(is_safe) {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', r#"'"'"'"#))
    }
}

/// Returns a text as one argument for PowerShell.
fn quote_for_powershell(text: &str) -> String {
    let is_safe = |c: char| c.is_ascii_alphanumeric() || r"\:./-_".contains(c);
    if !text.is_empty() && text.chars().all(is_safe) {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', "''"))
    }
}
