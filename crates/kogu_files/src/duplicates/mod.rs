//! The tool that finds files with the same content.

mod check;
mod search;
#[cfg(test)]
mod tests;

use std::{collections::HashMap, fs, path::PathBuf};

use jiff::tz::TimeZone;
use kogu_tool::{
    Choice, Control, Field, FileEntry, FileGroup, Files, Group, Info, Input, Problem, Report, Tone,
    Tool, Trigger, Wants, format,
};

use crate::{disk, walk::Skipped};
use search::{Candidate, Places};

static INFO: Info = Info {
    id: "duplicates",
    name: "Duplicate Files",
    summary: "Find files with the same content",
    group: Group::Files,
    keywords: &["duplicate", "copies", "same files", "clean up"],
    icon: "copy",
    contacts: None,
};

const OLDEST: &str = "oldest";
const NEWEST: &str = "newest";
const SHORTEST: &str = "shortest";
const KEEPS: &[Choice] = &[
    Choice::new(OLDEST, "The oldest file"),
    Choice::new(NEWEST, "The newest file"),
    Choice::new(SHORTEST, "The shortest path"),
];
/// The highest value of the field for the smallest size, in kilobytes.
const LARGEST_MINIMUM: i64 = 10_000_000;

/// The bytes of a kilobyte in the texts of the app and in the Finder.
const KILOBYTE: u64 = 1000;
/// The highest number of files in the list.
const FILES_SHOWN: usize = 10_000;

/// The explanation of the folders.
const HELP: &str = "Kogu does not open packages, such as apps. It selects no files inside Git \
                    repositories and system folders.";
/// The folders with the files of macOS and of the apps. An app can need each of two equal
/// files. macOS puts the folders `/etc`, `/tmp`, and `/var` into `/private`.
const PLACES: &[&str] = &[
    "/Applications",
    "/Library",
    "/System",
    "/opt",
    "/private",
    "/usr",
];
/// The folders with the same purpose in the home folder.
const HOME_PLACES: &[&str] = &["Applications", "Library"];
/// The folders in the home folder with the documents of iCloud Drive and of other services.
/// The user owns the files, although the folders are in a protected one.
const DOCUMENT_PLACES: &[&str] = &["Library/Mobile Documents", "Library/CloudStorage"];

/// Finds files with the same content.
#[derive(Debug)]
pub struct Duplicates {
    places: Places,
}

impl Default for Duplicates {
    fn default() -> Self {
        let mut places = Places {
            protected: PLACES.iter().map(PathBuf::from).collect(),
            documents: Vec::new(),
        };
        if let Some(home) = std::env::home_dir() {
            // The search uses paths without symbolic links.
            let home = fs::canonicalize(&home).unwrap_or(home);
            let inside = |places: &'static [&str]| places.iter().map(|place| home.join(place));
            places.protected.extend(inside(HOME_PLACES));
            places.documents.extend(inside(DOCUMENT_PLACES));
        }
        Self { places }
    }
}

impl Tool for Duplicates {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn fields(&self, _: &Input) -> Vec<Field> {
        vec![
            Field::paths("source", "Folders", Wants::Folders).help(HELP),
            Field::choice("keeps", "Keep", KEEPS),
            Field::number("minimum", "Smallest size in KB", 1, 0, LARGEST_MINIMUM),
            Field::switch("includes_hidden", "Hidden files", false),
        ]
    }

    fn trigger(&self, _: &Input) -> Trigger {
        Trigger::Request { label: "Search" }
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        let roots = search::roots(input.paths("source"))?;
        let minimum = u64::try_from(input.number("minimum")).unwrap_or(0) * KILOBYTE;
        let mut skipped = Skipped::default();
        let includes_hidden = input.is_on("includes_hidden");
        let groups = search::search(
            &roots,
            minimum,
            includes_hidden,
            &self.places,
            &mut skipped,
            control,
        )?;
        let mut report = report(groups, input.choice("keeps"), &TimeZone::system());
        skipped.report(&mut report, "Kogu did not compare their content.");
        Ok(report)
    }

    fn check_removal(
        &self,
        input: &Input,
        paths: &[PathBuf],
        control: &Control,
    ) -> Result<HashMap<PathBuf, PathBuf>, Problem> {
        let roots = search::roots(input.paths("source"))?;
        check::check(&roots, input.is_on("includes_hidden"), paths, control)
    }
}

/// Puts the file that stays first, and the other files after it in the same order.
fn sort(group: &mut [Candidate], keeps: &str) {
    group.sort_by(|a, b| {
        let paths = || {
            let length = |file: &Candidate| file.path.as_os_str().len();
            length(a).cmp(&length(b)).then_with(|| a.path.cmp(&b.path))
        };
        // A copy often has the time of the original, but it has another creation time.
        let times = || (a.modified, a.created).cmp(&(b.modified, b.created));
        match keeps {
            NEWEST => times().reverse().then_with(paths),
            SHORTEST => paths(),
            _ => times().then_with(paths),
        }
    });
}

/// Returns the bytes that the copies in a group use in addition to the first file.
fn surplus(group: &[Candidate]) -> u64 {
    let copies = group.iter().skip(1);
    copies.map(|file| file.size).fold(0, u64::saturating_add)
}

fn report(mut groups: Vec<Vec<Candidate>>, keeps: &str, zone: &TimeZone) -> Report {
    if groups.is_empty() {
        return Report::new().note(Tone::Good, "Kogu found no files with the same content.");
    }
    for group in &mut groups {
        sort(group, keeps);
    }
    groups.sort_by(|a, b| {
        let surplus = surplus(b).cmp(&surplus(a));
        surplus.then_with(|| a[0].path.cmp(&b[0].path))
    });
    let copies: usize = groups.iter().map(|group| group.len() - 1).sum();
    let used = groups.iter().flat_map(|group| &group[1..]);
    let used = used
        .filter(|file| file.names == 1)
        .fold(0_u64, |sum, file| sum.saturating_add(file.used));
    let (files, verb) = match copies {
        1 => ("1 file is a copy".to_owned(), "It uses"),
        _ => (
            format!("{} are copies", format::count(copies, "file")),
            "They use",
        ),
    };
    let mut report = Report::new().note(
        Tone::Plain,
        format!(
            "{files} of another file. {verb} up to {} on the disk.",
            format::bytes(used)
        ),
    );
    let mut shown = 0;
    let complete = groups.len();
    let groups: Vec<_> = groups
        .into_iter()
        .take_while(|group| {
            shown += group.len();
            shown <= FILES_SHOWN || shown == group.len()
        })
        .map(|group| file_group(&group, zone))
        .collect();
    if groups.len() < complete {
        report = report.note(
            Tone::Caution,
            format!(
                "The list contains the {} with the largest copies. The search found {}.",
                format::count(groups.len(), "group"),
                format::count(complete, "group")
            ),
        );
    }
    report.with(Files {
        title: "Files with the same content".to_owned(),
        groups,
    })
}

fn file_group(group: &[Candidate], zone: &TimeZone) -> FileGroup {
    let files = group
        .iter()
        .enumerate()
        .take(FILES_SHOWN)
        .map(|(index, file)| {
            let mut detail = format!("Changed {}", disk::date(file.modified, zone));
            if file.names > 1 {
                // The removal of one name does not free the space.
                detail.push_str(&format!(", {} names", file.names));
            }
            if let Some(protection) = file.protection {
                detail.push_str(", ");
                detail.push_str(protection.text());
            }
            FileEntry {
                path: file.path.clone(),
                detail,
                is_selected: index > 0 && file.names == 1 && file.protection.is_none(),
            }
        });
    FileGroup {
        title: format!("{} copies", format::number(group.len() as u64)),
        detail: format!("{} each", format::bytes(group[0].size)),
        files: files.collect(),
    }
}
