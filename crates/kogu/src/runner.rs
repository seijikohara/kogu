//! Runs one tool for the values of its form.

use std::{sync::Arc, time::Duration};

use gpui_kit::{Context, EventEmitter, Task};
use kogu_tool::{Control, Input, Problem, Progress, Report, Tool};

use crate::work;

/// The time between a change and the run. Several changes in this time cause one run.
pub const LIVE_DELAY: Duration = Duration::from_millis(150);
/// The time after which the page shows that the tool runs. A shorter run would only
/// flicker.
pub const SLOW_AFTER: Duration = Duration::from_millis(300);
/// The time between two readings of the progress.
pub const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

/// The highest number of the runs of a tool that did not end. A tool can need a long time
/// to notice that nobody wants its result, and each run has its own thread.
pub const MAX_UNFINISHED: usize = 4;

/// A tool ended. A canceled tool sends no event.
#[derive(Clone, Debug, PartialEq)]
pub struct Finished {
    /// The input of the run. The form can have another input now.
    pub input: Input,
    pub result: Result<Arc<Report>, Problem>,
}

/// Runs a tool in the background. A new run cancels the previous one.
pub struct Runner {
    tool: Arc<dyn Tool>,
    run: Option<Run>,
    /// The number of the threads that still run the tool, also after a cancellation.
    unfinished: usize,
    last_id: u64,
}

struct Run {
    id: u64,
    /// The input while the run waits for the end of an earlier one.
    waiting: Option<Input>,
    control: Control,
    is_slow: bool,
    progress: Option<Progress>,
    /// The delay before the run, and the readings of the progress.
    _tasks: [Task<()>; 2],
}

impl Drop for Run {
    fn drop(&mut self) {
        self.control.cancel();
    }
}

impl EventEmitter<Finished> for Runner {}

impl Runner {
    pub fn new(tool: Arc<dyn Tool>) -> Self {
        Self {
            tool,
            run: None,
            unfinished: 0,
            last_id: 0,
        }
    }

    /// Runs the tool soon, unless another call follows.
    pub fn run_later(&mut self, input: Input, cx: &mut Context<Self>) {
        self.begin(input, LIVE_DELAY, cx);
    }

    /// Runs the tool now.
    pub fn run_now(&mut self, input: Input, cx: &mut Context<Self>) {
        self.begin(input, Duration::ZERO, cx);
    }

    /// Stops the tool. Returns `false` if the tool does not run.
    pub fn cancel(&mut self, cx: &mut Context<Self>) -> bool {
        let is_running = self.run.take().is_some();
        if is_running {
            cx.notify();
        }
        is_running
    }

    /// Returns whether a result will arrive.
    pub fn is_active(&self) -> bool {
        self.run.is_some()
    }

    /// Returns whether the page has to show that the tool runs.
    pub fn is_slow(&self) -> bool {
        self.run.as_ref().is_some_and(|run| run.is_slow)
    }

    /// Returns whether the run starts only after the end of an earlier one.
    pub fn is_waiting(&self) -> bool {
        self.run.as_ref().is_some_and(|run| run.waiting.is_some())
    }

    /// Returns how much of the work is done, if the tool reports it.
    pub fn progress(&self) -> Option<&Progress> {
        self.run.as_ref()?.progress.as_ref()
    }

    /// Returns the connection to the tool.
    pub fn control(&self) -> Option<&Control> {
        self.run.as_ref().map(|run| &run.control)
    }

    fn begin(&mut self, input: Input, delay: Duration, cx: &mut Context<Self>) {
        // A tool that already runs stays visible while the next run waits.
        let is_slow = self.is_slow();
        self.last_id += 1;
        let start = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            // The window can be closed.
            let _ = this.update(cx, |this, cx| {
                if let Some(run) = &mut this.run {
                    run.waiting = Some(input);
                }
                this.start_waiting(cx);
            });
        });
        let watch = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay + SLOW_AFTER).await;
            while this.update(cx, |this, cx| this.read_progress(cx)).is_ok() {
                cx.background_executor().timer(PROGRESS_INTERVAL).await;
            }
        });
        self.run = Some(Run {
            id: self.last_id,
            waiting: None,
            control: Control::default(),
            is_slow,
            progress: None,
            _tasks: [start, watch],
        });
        cx.notify();
    }

    /// Starts the run after its delay, unless too many earlier runs did not end.
    fn start_waiting(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        if self.unfinished >= MAX_UNFINISHED {
            return;
        }
        let Some(run) = &mut self.run else { return };
        let Some(input) = run.waiting.take() else {
            return;
        };
        let (id, control) = (run.id, run.control.clone());
        self.unfinished += 1;
        let result = work::perform(
            {
                let (tool, input) = (self.tool.clone(), input.clone());
                move || tool.run(&input, &control)
            },
            cx,
        );
        // The task also counts the end of a canceled run, so the run does not own it.
        cx.spawn(async move |this, cx| {
            let result = result.await;
            // The window can be closed.
            let _ = this.update(cx, |this, cx| {
                this.unfinished -= 1;
                if this.run.as_ref().is_some_and(|run| run.id == id) {
                    let result = result
                        .unwrap_or_else(|_| Err(failure(this.tool.as_ref())))
                        .map(Arc::new);
                    this.run = None;
                    cx.emit(Finished { input, result });
                }
                this.start_waiting(cx);
            });
        })
        .detach();
    }

    fn read_progress(&mut self, cx: &mut Context<Self>) {
        let Some(run) = &mut self.run else { return };
        let progress = run.control.progress();
        if !run.is_slow || run.progress != progress {
            run.is_slow = true;
            run.progress = progress;
            cx.notify();
        }
    }
}

/// Explains a panic of a tool.
pub fn failure(tool: &dyn Tool) -> Problem {
    let info = tool.info();
    log::error!("{} ended with a panic", info.id);
    Problem::new(format!("{} failed because of an error in Kogu.", info.name))
        .hint("Change the input, or report the error on the website of Kogu.")
}
