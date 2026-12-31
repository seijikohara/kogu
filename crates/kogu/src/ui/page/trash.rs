//! Moves the files of a result to the Trash.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui_kit::{
    App, Context, Global, Task, Window,
    component::{WindowExt as _, dialog::DialogId},
};
use kogu_files::removal::{self, Stop};
use kogu_tool::{Control, Input, Problem, format};
use kogu_ui::notices;

use super::{Outcome, Page, earlier::are_equal};
use crate::{runner::PROGRESS_INTERVAL, ui::dialogs, work};

/// The number of the files whose names the question contains.
const NAMES_SHOWN: usize = 3;
/// The longest name in the question, in characters. The name uses at most two lines.
const NAME_LIMIT: usize = 60;

type Move = dyn Fn(&Path) -> Result<(), String> + Send + Sync;

/// The function that moves a file to the Trash. The tests replace it, so they never use
/// the Trash of the user.
#[derive(Clone)]
pub struct Trash(Arc<Move>);

impl Global for Trash {}

impl Trash {
    /// Uses a function that returns the reason of a failure.
    pub fn new(function: impl Fn(&Path) -> Result<(), String> + Send + Sync + 'static) -> Self {
        Self(Arc::new(function))
    }

    /// Uses the Trash of macOS.
    pub fn of_macos() -> Self {
        Self::new(|path| kogu_macos::move_to_trash(path).map_err(|failure| failure.reason))
    }
}

/// The way to the answer of the user.
pub(super) enum Question {
    /// The app reads the sizes of the files. The end of the task forgets the question.
    Measuring { _task: Task<()> },
    /// The user can answer in the dialog.
    Asking(DialogId),
}

/// The files that the app checks and moves now.
pub(super) struct Removal {
    control: Control,
    count: usize,
    _tasks: [Task<()>; 2],
}

impl Removal {
    pub fn cancel(&self) {
        self.control.cancel();
    }

    /// Explains what the app does now.
    pub fn text(&self) -> String {
        let progress = self.control.progress().map(|progress| progress.text);
        let text = progress.filter(|text| !text.is_empty());
        text.unwrap_or_else(|| format!("Checking {}…", format::count(self.count, "file")))
    }
}

impl Page {
    /// Asks before the files move to the Trash.
    pub(super) fn ask_to_remove(
        &mut self,
        paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() || self.removal.is_some() || self.is_asking(window, cx) {
            return;
        }
        let (measured, revision) = (paths.clone(), self.revision);
        let size = work::perform(move || size(&measured), cx);
        let task = cx.spawn_in(window, async move |this, cx| {
            let size = size.await.unwrap_or_default();
            // The window can be closed.
            let _ = this.update_in(cx, |this, window, cx| {
                this.question = None;
                if !this.still_shows(revision, window, cx) {
                    return;
                }
                let page = cx.weak_entity();
                let title = format!("Move {} to the Trash?", format::count(paths.len(), "file"));
                let explanation = describe(&paths, size);
                let perform = move |window: &mut Window, cx: &mut App| {
                    let paths = paths.clone();
                    let _ = page.update(cx, |page, cx| page.remove(paths, revision, window, cx));
                };
                let dialog =
                    dialogs::confirm(title, "Move to Trash", explanation, perform, window, cx);
                this.question = Some(Question::Asking(dialog));
            });
        });
        self.question = Some(Question::Measuring { _task: task });
    }

    fn is_asking(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match &self.question {
            Some(Question::Measuring { .. }) => true,
            // The dialog tells nobody that the user canceled it.
            Some(Question::Asking(dialog)) => window.active_dialog(cx) == Some(*dialog),
            None => false,
        }
    }

    /// Returns whether the page still shows the result of a question. Otherwise it tells
    /// the user why no file moves.
    fn still_shows(&self, revision: usize, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.is_outdated {
            self.refuse_removal(window, cx);
        } else if self.revision != revision {
            let title = "No file moved to the Trash";
            let message = "The result changed, so Kogu moved no file. Select the files again.";
            notices::inform(title, message, window, cx);
        }
        !self.is_outdated && self.revision == revision
    }

    /// Runs the tool again if the page still shows or awaits the result for the values of
    /// the moved files. Another result stays.
    fn renew_list(&self, input: Input, cx: &mut Context<Self>) {
        let is_present = if self.runner.read(cx).is_active() {
            let form = self.form.read(cx);
            are_equal(&input, &form.input(cx), form.fields())
        } else {
            matches!(&self.outcome, Outcome::Report(present) if *present == input)
        };
        if is_present {
            self.runner
                .update(cx, |runner, cx| runner.run_now(input, cx));
        }
    }

    fn remove(
        &mut self,
        paths: Vec<PathBuf>,
        revision: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.still_shows(revision, window, cx) {
            return;
        }
        // The check compares the files as the tool did, so it needs the values of the
        // result.
        let Outcome::Report(input) = self.outcome.clone() else {
            return;
        };
        let (control, count) = (Control::default(), paths.len());
        let (tool, trash) = (self.tool.clone(), cx.global::<Trash>().clone());
        let work = work::perform(
            {
                let (control, input) = (control.clone(), input.clone());
                move || {
                    let mut trash = |path: &Path| (trash.0)(path);
                    removal::remove(tool.as_ref(), &input, &paths, &control, &mut trash)
                }
            },
            cx,
        );
        let task = cx.spawn_in(window, async move |this, cx| {
            let result = work.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.removal = None;
                let has_moved = match result {
                    Ok(result) => report(&result, window, cx),
                    Err(work::Panicked) => {
                        let reason = "The check failed because of an error in Kogu.";
                        notices::show_error("Kogu cannot check the files", reason, window, cx);
                        // An earlier file can be in the Trash.
                        true
                    }
                };
                if has_moved {
                    this.renew_list(input, cx);
                }
                cx.notify();
            });
        });
        let watch = cx.spawn(async move |this, cx| {
            // The end of the removal ends the task.
            while this.update(cx, |_, cx| cx.notify()).is_ok() {
                cx.background_executor().timer(PROGRESS_INTERVAL).await;
            }
        });
        self.removal = Some(Removal {
            control,
            count,
            _tasks: [task, watch],
        });
        cx.notify();
    }
}

/// Tells the user the end of a removal. Returns whether the files on the disk can differ
/// from the result.
fn report(
    result: &Result<removal::Removal<String>, Problem>,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    match result {
        Err(problem) if problem.is_canceled() => {
            notices::inform("No file moved to the Trash", "", window, cx);
            false
        }
        Err(problem) => {
            let message = format!("{} {}", problem.message, problem.hint);
            notices::show_error("No file moved to the Trash", message, window, cx);
            false
        }
        Ok(removal) => {
            let (title, message) = explain(removal);
            if removal.stop.is_none() {
                notices::inform(title, message, window, cx);
            } else {
                notices::show_error(title, message, window, cx);
            }
            true
        }
    }
}

/// Returns the number of the files that moved, and why the other files did not move.
fn explain(removal: &removal::Removal<String>) -> (String, String) {
    let (moved, left) = (removal.moved.len(), removal.left.len());
    let Some(stop) = &removal.stop else {
        let title = format!("Moved {} to the Trash", format::count(moved, "file"));
        return (title, String::new());
    };
    let reason = match stop {
        Stop::Changed(file) => {
            format!("{} changed after the check.", format::file_name(file))
        }
        Stop::CopyChanged { file, copy } => format!(
            "{} must stay, because the equal file {} changed or disappeared.",
            format::file_name(file),
            copy.display()
        ),
        Stop::Failed(file, reason) => format!("{}: {reason}", format::file_name(file)),
        Stop::Canceled => "You stopped Kogu.".to_owned(),
    };
    let title = format!(
        "Moved {moved} of {} to the Trash",
        format::count(moved + left, "file")
    );
    let verb = if left == 1 { "stays" } else { "stay" };
    let rest = format!("{} {verb} at the old place.", format::count(left, "file"));
    (title, format!("{reason}\n{rest}"))
}

/// Returns the text of the question.
fn describe(paths: &[PathBuf], size: u64) -> String {
    let mut names: Vec<_> = paths
        .iter()
        .take(NAMES_SHOWN)
        .map(|path| short_name(path))
        .collect();
    let more = paths.len() - names.len();
    if more > 0 {
        names.push(format!(
            "{more} more file{}",
            if more == 1 { "" } else { "s" }
        ));
    }
    let names = match names.as_slice() {
        [first, second] => format!("{first} and {second}"),
        [first @ .., last] if !first.is_empty() => format!("{}, and {last}", first.join(", ")),
        _ => names.concat(),
    };
    format!(
        "{names}. Size: {}. Kogu checks the files again before they move.",
        format::bytes(size)
    )
}

/// Returns the name of a file in one line. A long name keeps its start and its end, which
/// contains the type.
fn short_name(path: &Path) -> String {
    let name = format::file_name(path);
    let characters: Vec<char> = name
        .chars()
        .map(|part| if part.is_control() { ' ' } else { part })
        .collect();
    if characters.len() <= NAME_LIMIT {
        return characters.into_iter().collect();
    }
    let half = NAME_LIMIT / 2;
    let start = characters[..half].iter();
    let end = characters[characters.len() - half..].iter();
    start.chain(['…'].iter()).chain(end).collect()
}

/// Returns the size of the files. A file that is not readable has no size.
fn size(paths: &[PathBuf]) -> u64 {
    let sizes = paths.iter().filter_map(|path| {
        let metadata = fs::symlink_metadata(path).ok()?;
        Some(metadata.len())
    });
    sizes.sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn explained(moved: &[&str], left: &[&str], stop: Option<Stop<String>>) -> (String, String) {
        let paths = |names: &[&str]| names.iter().map(PathBuf::from).collect();
        explain(&removal::Removal {
            moved: paths(moved),
            left: paths(left),
            stop,
        })
    }

    #[test]
    fn the_question_names_three_files() {
        let paths: Vec<_> = ["a", "b", "c", "d", "e", "f", "g"]
            .map(|name| PathBuf::from(format!("/x/{name}.txt")))
            .to_vec();
        let end = "Size: 1.20 MB. Kogu checks the files again before they move.";
        for (count, names) in [
            (1, "a.txt"),
            (2, "a.txt and b.txt"),
            (3, "a.txt, b.txt, and c.txt"),
            (4, "a.txt, b.txt, c.txt, and 1 more file"),
            (7, "a.txt, b.txt, c.txt, and 4 more files"),
        ] {
            let text = describe(&paths[..count], 1_200_000);
            assert_eq!(text, format!("{names}. {end}"));
        }
    }

    #[test]
    fn a_long_name_keeps_its_start_and_its_end() {
        let name = |text: &str| short_name(&Path::new("/x").join(text));
        assert_eq!(name("a\nb"), "a b");
        let text = "あ".repeat(NAME_LIMIT);
        assert_eq!(name(&text), text);
        let long = name(&format!("start{}.txt", "あ".repeat(100)));
        assert_eq!(long.chars().count(), NAME_LIMIT + 1);
        assert!(long.starts_with("startあ") && long.ends_with("あ.txt"));
        assert!(long.contains('…'));
    }

    #[test]
    fn the_user_learns_what_moved_and_why_the_rest_stays() {
        let (title, message) = explained(&["/a", "/b"], &[], None);
        assert_eq!(title, "Moved 2 files to the Trash");
        assert_eq!(message, "");
        let stop = Stop::Failed("/x/b".into(), "The volume has no trash.".to_owned());
        let (title, message) = explained(&["/a"], &["/x/b", "/c"], Some(stop));
        assert_eq!(title, "Moved 1 of 3 files to the Trash");
        assert_eq!(
            message,
            "b: The volume has no trash.\n2 files stay at the old place."
        );
        let (file, copy) = ("/x/b".into(), "/y/c".into());
        let stop = Stop::CopyChanged { file, copy };
        let (title, message) = explained(&[], &["/x/b"], Some(stop));
        assert_eq!(title, "Moved 0 of 1 file to the Trash");
        assert_eq!(
            message,
            "b must stay, because the equal file /y/c changed or disappeared.\n\
             1 file stays at the old place."
        );
        let (_, message) = explained(&[], &["/b"], Some(Stop::Changed("/b".into())));
        assert!(message.starts_with("b changed after the check."));
        let (_, message) = explained(&[], &["/b"], Some(Stop::Canceled));
        assert!(message.starts_with("You stopped Kogu."));
    }
}
