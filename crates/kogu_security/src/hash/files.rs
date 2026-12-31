//! Calculates the hashes of several files, and compares them with a checksum file.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use kogu_tool::{
    Cell, Column, Content, Control, Input, Language, Problem, Progress, Report, Table, Text, Tone,
    format,
};

use super::{
    method::{self, Method},
    reader,
    sums::{Sums, line},
};
use crate::bytes;

/// The longest checksum file, in bytes. A line has some 100 bytes.
const SUMS_LIMIT: u64 = 20_000_000;
/// The number of rows that the window shows.
const FILES_LIMIT: usize = 100_000;
/// The number of names in a sentence.
const NAMES_SHOWN: usize = 5;

/// The result for one file.
enum State {
    Correct,
    Different,
    /// The checksum file has a hash with another method.
    Other,
    /// The checksum file has no hash for the file.
    Missing,
    Unreadable,
}

impl State {
    const fn text(&self) -> (&'static str, Tone) {
        match self {
            Self::Correct => ("Correct", Tone::Good),
            Self::Different => ("Different", Tone::Bad),
            Self::Other => ("Other method", Tone::Caution),
            Self::Missing => ("No checksum", Tone::Caution),
            Self::Unreadable => ("Not readable", Tone::Bad),
        }
    }
}

/// The files with each state, and the entries that belong to a file.
#[derive(Default)]
struct Summary {
    files: usize,
    correct: usize,
    different: usize,
    missing: usize,
    unreadable: usize,
    /// The methods of the hashes with the state [`State::Other`].
    other: Vec<Method>,
    /// The other methods that a different hash can have.
    possible: Vec<Method>,
    used: BTreeSet<usize>,
}

pub fn run(input: &Input, control: &Control) -> Result<Report, Problem> {
    let paths = input.paths("paths");
    if paths.len() > FILES_LIMIT {
        let limit = format::number(FILES_LIMIT as u64);
        return Err(Problem::new("The list contains too many files.")
            .hint(format!("Choose {limit} files or fewer."))
            .in_field("paths"));
    }
    let checksums = input.content("checksums").text(SUMS_LIMIT)?;
    let sums = (!checksums.trim().is_empty()).then(|| Sums::read(&checksums));
    let id = input.choice("algorithm");
    let method = Method::ALL.into_iter().find(|method| method.id() == id);
    let method = method.unwrap_or(Method::Sha256);

    let folder = common_folder(paths);
    let mut summary = Summary {
        files: paths.len(),
        ..Summary::default()
    };
    let mut rows = Vec::with_capacity(paths.len());
    let mut text = String::new();
    for (index, path) in paths.iter().enumerate() {
        control.check()?;
        if index > 0 {
            control.report(Progress {
                done: index as u64,
                total: Some(paths.len() as u64),
                text: format!(
                    "{} of {}",
                    format::number(index as u64),
                    format::count(paths.len(), "file")
                ),
            });
        }
        let name = path.strip_prefix(&folder).unwrap_or(path).to_string_lossy();
        let mut row = vec![Cell::from(name.as_ref())];
        let state = match hash_file(path, method, control) {
            Ok((size, hash)) => {
                text.push_str(&line(&hash, &name));
                row.push(Cell::ordered(format::bytes(size), size as f64));
                row.push(hash.as_str().into());
                let sums = sums.as_ref();
                sums.map(|sums| summary.compare(sums, path, method, &hash))
            }
            Err(problem) if problem.is_canceled() => return Err(problem),
            Err(problem) => {
                row.push(Cell::default());
                row.push(Cell::from(problem.message).tone(Tone::Bad));
                summary.unreadable += 1;
                Some(State::Unreadable)
            }
        };
        if sums.is_some() {
            let (text, tone) = state.unwrap_or(State::Missing).text();
            row.push(Cell::from(text).tone(tone));
        }
        rows.push(row);
    }

    let mut report = summary.report(sums.as_ref(), method);
    let mut columns = vec![
        Column::new("Name"),
        Column::number("Size"),
        Column::code(method.name()),
    ];
    if sums.is_some() {
        columns.push(Column::new("Result"));
    }
    report.push(Table {
        title: "Files".to_owned(),
        columns,
        rows,
    });
    if !text.is_empty() {
        let title = "Checksum file";
        report.push(Text::new(title, text, Language::Plain, "checksums"));
    }
    Ok(report)
}

fn hash_file(path: &Path, method: Method, control: &Control) -> Result<(u64, String), Problem> {
    // Only a key can prevent the start.
    let mut hashers: Vec<_> = method.start(&[]).into_iter().collect();
    let size = reader::feed(Content::File(path), &mut hashers, control)?;
    let hash = hashers.pop().map(|hasher| bytes::hex(&hasher.finish()));
    Ok((size, hash.unwrap_or_default()))
}

/// Returns the folder that contains all files.
fn common_folder(paths: &[PathBuf]) -> PathBuf {
    let mut folders = paths.iter().filter_map(|path| path.parent());
    let first = folders.next().unwrap_or(Path::new("")).to_owned();
    folders.fold(first, |common, folder| {
        let pairs = common.components().zip(folder.components());
        let equal = pairs.take_while(|(left, right)| left == right);
        equal.map(|(part, _)| part).collect()
    })
}

impl Summary {
    fn compare(&mut self, sums: &Sums, path: &Path, method: Method, hash: &str) -> State {
        let found = sums.find(path, self.files == 1);
        self.used.extend(&found);
        let entries = || found.iter().map(|position| &sums.entries[*position]);
        let mut same = entries().filter(|entry| entry.methods().contains(&method));
        if found.is_empty() {
            self.missing += 1;
            State::Missing
        } else if same.clone().any(|entry| entry.hash == hash) {
            self.correct += 1;
            State::Correct
        } else if let Some(entry) = same.next() {
            self.different += 1;
            add_new(&mut self.possible, entry.methods());
            self.possible.retain(|other| *other != method);
            State::Different
        } else {
            for entry in entries() {
                add_new(&mut self.other, entry.methods());
            }
            State::Other
        }
    }

    /// Returns `2 of 3 files are` or `The file is`.
    fn subject(&self, amount: usize) -> String {
        let verb = if amount == 1 { "is" } else { "are" };
        match self.files {
            1 => "The file is".to_owned(),
            files if files == amount => format!("All {} are", format::count(files, "file")),
            files => format!(
                "{} of {} {verb}",
                format::number(amount as u64),
                format::count(files, "file")
            ),
        }
    }

    /// Returns the sentences about the files. The most important one is the first.
    fn report(&self, sums: Option<&Sums>, method: Method) -> Report {
        let mut report = Report::new();
        if self.different > 0 {
            let text = format!("{} different.", self.subject(self.different));
            report = report.note(Tone::Bad, text);
        }
        if self.unreadable > 0 {
            let text = format!("{} not readable.", self.subject(self.unreadable));
            report = report.note(Tone::Bad, text);
        }
        let Some(sums) = sums else {
            return report;
        };
        if sums.entries.is_empty() {
            let text = "The checksum file contains no hash that the tool knows.";
            return report.note(Tone::Caution, text);
        }
        if !self.other.is_empty() {
            let names = method::list(&self.other, "or");
            let text =
                format!("The checksum file contains {names} hashes. Select the algorithm {names}.");
            report = report.note(Tone::Caution, text);
        }
        if self.correct > 0 {
            let tone = if self.correct == self.files {
                Tone::Good
            } else {
                Tone::Plain
            };
            report = report.note(tone, format!("{} correct.", self.subject(self.correct)));
        }
        if self.correct == 0 && !self.possible.is_empty() {
            let text = format!(
                "A {} hash has the same length as a {} hash. The checksum file does not name the method.",
                method::list(&self.possible, "or"),
                method.name()
            );
            report = report.note(Tone::Plain, text);
        }
        if self.missing > 0 {
            let files = format::count(self.missing, "file");
            let text = format!("The checksum file has no hash for {files}.");
            report = report.note(Tone::Caution, text);
        }
        let unused = (0..sums.entries.len()).filter(|position| !self.used.contains(position));
        let unused: Vec<_> = unused
            .map(|position| sums.entries[position].name.as_str())
            .filter(|name| !name.is_empty())
            .collect();
        if !unused.is_empty() {
            let mut names = unused[..unused.len().min(NAMES_SHOWN)].join(", ");
            if unused.len() > NAMES_SHOWN {
                let more = format::number((unused.len() - NAMES_SHOWN) as u64);
                names = format!("{names}, and {more} more");
            }
            let text =
                format!("The list does not contain these files of the checksum file: {names}.");
            report = report.note(Tone::Plain, text);
        }
        if sums.unknown_lines > 0 {
            let lines = format::count(sums.unknown_lines, "line");
            let text =
                format!("The tool skipped {lines} of the checksum file without a known hash.");
            report = report.note(Tone::Caution, text);
        }
        report
    }
}

fn add_new(methods: &mut Vec<Method>, more: Vec<Method>) {
    for method in more {
        if !methods.contains(&method) {
            methods.push(method);
        }
    }
}
