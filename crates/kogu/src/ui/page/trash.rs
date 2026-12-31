//! Moves the files of a result to the Trash.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui_kit::{App, Context, Global, Task, Window};
use kogu_tool::{Control, Problem, Progress, format};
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

/// The files that did not move, and the reasons.
struct Moved {
    count: usize,
    failures: Vec<String>,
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
                    tool.check_removal(&input, &paths, &control)?;
                    move_all(&paths, &trash, &control)
                }
            },
            cx,
        );
        let task = cx.spawn_in(window, async move |this, cx| {
            let result = work.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.removal = None;
                let has_moved = match result {
                    Ok(result) => report(&result, count, window, cx),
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
    result: &Result<Moved, Problem>,
    count: usize,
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
        Ok(moved) if moved.failures.is_empty() && moved.count == count => {
            let title = format!("Moved {} to the Trash", format::count(count, "file"));
            notices::inform(title, "", window, cx);
            true
        }
        Ok(moved) => {
            let title = format!(
                "Moved {} of {} to the Trash",
                moved.count,
                format::count(count, "file")
            );
            let message = if moved.failures.is_empty() {
                "You stopped Kogu. The other files stay in their folders.".to_owned()
            } else {
                moved.failures.join("\n")
            };
            notices::show_error(title, message, window, cx);
            true
        }
    }
}

/// Moves the files one after the other, until the user stops the work. The failure of one
/// file does not stop the others.
fn move_all(paths: &[PathBuf], trash: &Trash, control: &Control) -> Result<Moved, Problem> {
    // The check returned without an error, but the user can have stopped it.
    control.check()?;
    let mut moved = Moved {
        count: 0,
        failures: Vec::new(),
    };
    for (position, path) in paths.iter().enumerate() {
        if control.is_canceled() {
            break;
        }
        control.report(Progress {
            done: position as u64,
            total: Some(paths.len() as u64),
            text: format!("Moving file {} of {}…", position + 1, paths.len()),
        });
        match (trash.0)(path) {
            Ok(()) => moved.count += 1,
            Err(reason) => {
                let name = format::file_name(path);
                moved.failures.push(format!("{name}: {reason}"));
            }
        }
    }
    Ok(moved)
}

/// Returns the size of the files. A file that is not readable has no size.
fn size(paths: &[PathBuf]) -> u64 {
    let sizes = paths.iter().filter_map(|path| {
        let metadata = fs::symlink_metadata(path).ok()?;
        Some(metadata.len())
    });
    sizes.sum()
}
