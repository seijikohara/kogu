//! Runs the functions of the tools outside the main thread.
//!
//! Each job has its own thread. The threads of GPUI have a stack of 512 KB, which is too
//! small for a tool that reads deeply nested data.

use std::{
    collections::VecDeque,
    fmt,
    future::Future,
    sync::{Arc, Mutex, PoisonError},
    thread,
};

use futures_channel::oneshot;
use gpui_kit::{App, Global};

/// The stack of a thread, in bytes. The threads of the tests of the tools have 2 MB.
const STACK_SIZE: usize = 8 * 1024 * 1024;

type Job = Box<dyn FnOnce() + Send>;

/// A job ended with a panic, or macOS started no thread for the job. The message of the panic can contain a part of the input, so
/// no part of the app shows or stores it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Panicked;

/// Runs a function in the background. The end of the returned future does not stop the
/// function.
///
/// # Errors
///
/// The future returns [`Panicked`] if the function has no result.
pub fn perform<T: Send + 'static, F: FnOnce() -> T + Send + 'static>(
    function: F,
    cx: &App,
) -> impl Future<Output = Result<T, Panicked>> + use<T, F> {
    let (sender, result) = oneshot::channel();
    // The task of GPUI sends the result, because the scheduler of the tests accepts no
    // message from another thread.
    let job: Job = Box::new(move || {
        // Nobody waits for the result of a canceled job.
        let _ = sender.send(run_in_thread(function));
    });
    if let Some(held) = cx.try_global::<Held>() {
        held.push(job);
    } else {
        cx.background_executor()
            .spawn(async move { job() })
            .detach();
    }
    // The sender disappears without a result if the app quits.
    async move { result.await.unwrap_or(Err(Panicked)) }
}

/// Waits for the function. A panic ends only the thread of the function.
fn run_in_thread<T: Send + 'static>(
    function: impl FnOnce() -> T + Send + 'static,
) -> Result<T, Panicked> {
    thread::Builder::new()
        .name("tool".to_owned())
        .stack_size(STACK_SIZE)
        .spawn(function)
        .map_err(|error| {
            log::error!("macOS starts no thread for a tool: {error}");
            Panicked
        })?
        .join()
        .map_err(|_| Panicked)
}

/// The jobs that wait for a test or for a picture. Without the value, each job starts at
/// once.
#[derive(Clone, Default)]
pub struct Held(Arc<Mutex<VecDeque<Job>>>);

impl Global for Held {}

impl fmt::Debug for Held {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Held({} jobs)", self.count())
    }
}

impl Held {
    /// Holds all later jobs, so the window stays in the state during a job.
    pub fn install(cx: &mut App) -> Self {
        let held = Self::default();
        cx.set_global(held.clone());
        held
    }

    /// Returns the number of the waiting jobs.
    pub fn count(&self) -> usize {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).len()
    }

    /// Runs the oldest job. Returns `false` without a job.
    pub fn run_next(&self) -> bool {
        // The job can add a job, so the lock ends first.
        let job = {
            let mut jobs = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            jobs.pop_front()
        };
        job.map(|job| job()).is_some()
    }

    fn push(&self, job: Job) {
        let mut jobs = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        jobs.push_back(job);
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::*;

    /// Needs more stack than a thread of GPUI has.
    fn use_stack(depth: usize) -> usize {
        let block = std::hint::black_box([depth; 128]);
        if depth == 0 {
            0
        } else {
            use_stack(depth - 1) + usize::from(block[0] > 0)
        }
    }

    #[gpui_kit::test]
    async fn a_job_has_a_large_stack_and_returns_its_panic(cx: &mut TestAppContext) {
        let job = cx.update(|cx| perform(|| use_stack(2_000), cx));
        assert_eq!(job.await, Ok(2_000));
        let job = cx.update(|cx| perform(|| -> u8 { panic!("the tool is wrong") }, cx));
        assert_eq!(job.await, Err(Panicked));
    }

    #[gpui_kit::test]
    async fn a_held_job_waits(cx: &mut TestAppContext) {
        let held = cx.update(Held::install);
        let job = cx.update(|cx| perform(|| 1, cx));
        cx.run_until_parked();
        assert_eq!(held.count(), 1);
        assert!(held.run_next());
        assert_eq!(job.await, Ok(1));
        assert!(!held.run_next());
    }
}
