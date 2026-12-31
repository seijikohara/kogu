//! The work of the editor outside the main thread.

use std::path::{Path, PathBuf};

use gpui_kit::{Context, Task, Window};
use kogu_tool::{Control, Problem, Progress};

use super::{HexEvent, HexView};
use crate::{
    runner::{PROGRESS_INTERVAL, SLOW_AFTER},
    work::{self, Panicked},
};

/// What a job does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobKind {
    /// Reads the file with the path.
    Open(PathBuf),
    /// Writes the file with the path.
    Save(PathBuf),
    Find,
    /// Reads a long text from the clipboard.
    Paste,
}

impl JobKind {
    /// Returns whether the bytes must stay until the end of the job. A new file replaces
    /// the bytes without a question, so a change during [`Self::Open`] would disappear.
    fn needs_bytes(&self) -> bool {
        matches!(self, Self::Open(_) | Self::Save(_) | Self::Paste)
    }

    fn text(&self) -> &'static str {
        match self {
            Self::Open(_) => "Opening…",
            Self::Save(_) => "Saving…",
            Self::Find => "Searching…",
            Self::Paste => "Pasting…",
        }
    }
}

pub(super) struct Job {
    kind: JobKind,
    control: Control,
    /// Whether the view shows the job. A shorter job would only flicker.
    is_slow: bool,
    progress: Option<Progress>,
    /// The end of the tasks discards the result.
    _tasks: [Task<()>; 2],
}

impl Drop for Job {
    fn drop(&mut self) {
        self.control.cancel();
    }
}

impl HexView {
    /// Returns whether the bytes cannot change now.
    pub(super) fn is_busy(&self) -> bool {
        self.job.as_ref().is_some_and(|job| job.kind.needs_bytes())
    }

    /// Returns whether another file replaces the present one soon.
    pub(super) fn is_opening(&self) -> bool {
        self.opened_path().is_some()
    }

    /// Returns the path of the file that a job opens now.
    pub(super) fn opened_path(&self) -> Option<&Path> {
        match &self.job.as_ref()?.kind {
            JobKind::Open(path) => Some(path),
            _ => None,
        }
    }

    /// Returns whether a job on another thread writes the document.
    pub fn is_saving(&self) -> bool {
        self.saved_path().is_some()
    }

    /// Returns the path of the file that a job writes now.
    pub(super) fn saved_path(&self) -> Option<&Path> {
        match &self.job.as_ref()?.kind {
            JobKind::Save(path) => Some(path),
            _ => None,
        }
    }

    /// Explains why the bytes cannot change now. `None` means that they can change.
    pub(super) fn obstacle(&self) -> Option<&'static str> {
        if self.is_opening() {
            Some("Kogu opens a file. Select “Stop” to change the present one.")
        } else if self.is_busy() {
            Some("Wait until the editor finishes the present work.")
        } else {
            None
        }
    }

    /// Tells the user why the bytes cannot change now, and returns whether they stay.
    pub(super) fn refuses_change(&mut self, cx: &mut Context<Self>) -> bool {
        let obstacle = self.obstacle();
        if let Some(text) = obstacle {
            self.complain(text, cx);
        }
        obstacle.is_some()
    }

    /// Runs a function in the background, and then continues with its result. A new job
    /// ends the previous one. Returns `false` if the bytes must stay until the end of the
    /// present job.
    pub(super) fn begin<T: Send + 'static>(
        &mut self,
        kind: JobKind,
        function: impl FnOnce(&Control) -> Result<T, Problem> + Send + 'static,
        then: impl FnOnce(&mut Self, Result<T, Problem>, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.is_busy() {
            return false;
        }
        let control = Control::default();
        let result = work::perform(
            {
                let control = control.clone();
                move || function(&control)
            },
            cx,
        );
        let work = cx.spawn_in(window, async move |this, cx| {
            let result = result.await;
            // The window can be closed.
            let _ = this.update_in(cx, |this, window, cx| {
                this.job = None;
                let result = result.unwrap_or_else(|Panicked| {
                    log::error!("the hex editor ended a job with a panic");
                    let message = "The hex editor failed because of an error in Kogu.";
                    Err(Problem::new(message).hint("Report the error on the website of Kogu."))
                });
                then(this, result, window, cx);
                cx.notify();
            });
        });
        let watch = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SLOW_AFTER).await;
            while this.update(cx, Self::read_progress).is_ok() {
                cx.background_executor().timer(PROGRESS_INTERVAL).await;
            }
        });
        self.job = Some(Job {
            kind,
            control,
            is_slow: false,
            progress: None,
            _tasks: [work, watch],
        });
        cx.notify();
        true
    }

    fn read_progress(&mut self, cx: &mut Context<Self>) {
        let Some(job) = &mut self.job else { return };
        let progress = job.control.progress();
        if !job.is_slow || job.progress != progress {
            job.is_slow = true;
            job.progress = progress;
            cx.notify();
        }
    }

    /// Asks the present job to end. The job sends its result first, so a stopped save
    /// never leaves a half file. A file that opens has no such result, and the volume can
    /// be slow, so the editor returns to the present file at once.
    pub fn stop(&mut self, cx: &mut Context<Self>) -> bool {
        let is_active = self.job.is_some();
        if self.is_opening() {
            self.job = None;
            self.message = None;
            cx.emit(HexEvent::Source(self.path().map(PathBuf::from)));
            cx.notify();
        } else if let Some(job) = &self.job {
            job.control.cancel();
        }
        is_active
    }

    /// Returns whether the view shows that a job runs.
    pub fn is_slow(&self) -> bool {
        self.job.as_ref().is_some_and(|job| job.is_slow)
    }

    /// Returns the text and the share of a slow job.
    pub(super) fn progress(&self) -> Option<(String, Option<f32>)> {
        let job = self.job.as_ref().filter(|job| job.is_slow)?;
        let progress = job.progress.as_ref();
        let text = match progress {
            Some(progress) if !progress.text.is_empty() => {
                format!("{} {}", job.kind.text(), progress.text)
            }
            _ => job.kind.text().to_owned(),
        };
        let share = progress.and_then(|progress| {
            let total = progress.total.filter(|total| *total > 0)?;
            Some((progress.done as f32 / total as f32 * 100.).min(100.))
        });
        Some((text, share))
    }
}
