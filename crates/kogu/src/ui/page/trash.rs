//! Moves the files of a result to the Trash.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui_kit::{App, Context, Global, Task, Window};
use kogu_files::removal::{self, Stop};
use kogu_tool::{Control, Problem, format};
use kogu_ui::notices;

use super::{Outcome, Page};
use crate::{runner::PROGRESS_INTERVAL, ui::dialogs, work};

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
        if paths.is_empty() || self.removal.is_some() {
            return;
        }
        let measured = paths.clone();
        let size = work::perform(move || size(&measured), cx);
        cx.spawn_in(window, async move |this, cx| {
            let size = size.await.unwrap_or_default();
            // The window can be closed.
            let _ = this.update_in(cx, |_, window, cx| {
                let page = cx.weak_entity();
                let title = format!("Move {} to the Trash?", format::count(paths.len(), "file"));
                let explanation = format!(
                    "Size: {}. Kogu checks the files again before they move.",
                    format::bytes(size)
                );
                let perform = move |window: &mut Window, cx: &mut App| {
                    let paths = paths.clone();
                    let _ = page.update(cx, |page, cx| page.remove(paths, window, cx));
                };
                dialogs::confirm(title, "Move to Trash", explanation, perform, window, cx);
            });
        })
        .detach();
    }

    fn remove(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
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
                    this.runner
                        .update(cx, |runner, cx| runner.run_now(input, cx));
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
