//! The tool that shows the changes in a folder.

mod session;
mod snapshot;
#[cfg(test)]
mod snapshot_tests;
#[cfg(test)]
mod tests;

use globset::{Glob, GlobSet, GlobSetBuilder};
use kogu_tool::{
    Control, EventSink, Field, Group, Info, Input, Problem, Report, Session, Tool, Trigger, Wants,
};

use crate::disk;

static INFO: Info = Info {
    id: "file-watch",
    name: "File Watch",
    summary: "Show the changes in a folder while they happen",
    group: Group::Files,
    keywords: &[
        "watch", "monitor", "fsevents", "changes", "created", "deleted",
    ],
    icon: "eye",
    contacts: None,
};

/// The number of changes after which the watch stops. The window keeps all of them.
const CHANGES_SHOWN: usize = 10_000;

/// Shows the changes in a folder.
#[derive(Debug)]
pub struct FileWatch;

impl Tool for FileWatch {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn fields(&self, _: &Input) -> Vec<Field> {
        vec![
            Field::paths("source", "Folder", Wants::Folder),
            Field::line("ignores", "Ignore")
                .hint("*.tmp, .git")
                .help("Separate the names with commas. The character * replaces any text.")
                .optional(),
        ]
    }

    fn trigger(&self, _: &Input) -> Trigger {
        Trigger::Session {
            start: "Watch",
            stop: "Stop",
            can_send: false,
        }
    }

    fn run(&self, _: &Input, _: &Control) -> Result<Report, Problem> {
        Err(
            Problem::new("The tool shows changes only while it is active.")
                .hint("Start the watch."),
        )
    }

    fn start(
        &self,
        input: &Input,
        events: EventSink,
        control: &Control,
    ) -> Result<Box<dyn Session>, Problem> {
        let path = input.paths("source").first();
        let root = disk::folder(path.ok_or_else(|| Problem::new("There is no folder."))?)?;
        let ignores = ignores(input.text("ignores"))?;
        session::watch(&root, ignores, CHANGES_SHOWN, events, control)
    }
}

/// Reads the names that the watch ignores.
fn ignores(text: &str) -> Result<GlobSet, Problem> {
    let mut patterns = GlobSetBuilder::new();
    for pattern in text
        .split(',')
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        let glob = Glob::new(pattern).map_err(|_| {
            Problem::new(format!("{pattern} is not a name with a valid pattern."))
                .hint("Use * for any text, ? for one character, and [ab] for some characters.")
                .in_field("ignores")
        })?;
        patterns.add(glob);
    }
    patterns.build().map_err(|_| {
        Problem::new("The list of the ignored names is too long.")
            .hint("Use fewer names.")
            .in_field("ignores")
    })
}
