//! The connection between the window and a running tool.

use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicBool, Ordering},
};

use crate::Problem;

/// How much of its work a tool has done.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// The finished part, for example in bytes or in files.
    pub done: u64,
    /// The complete work. `None` if the tool does not know it.
    pub total: Option<u64>,
    /// What the tool does now, such as `12,400 files`.
    pub text: String,
}

/// Cancels a running tool, and transports its progress. All copies belong to the same
/// run.
#[derive(Clone, Debug, Default)]
pub struct Control {
    is_canceled: Arc<AtomicBool>,
    progress: Arc<Mutex<Option<Progress>>>,
}

impl Control {
    /// Asks the tool to stop.
    pub fn cancel(&self) {
        self.is_canceled.store(true, Ordering::Relaxed);
    }

    /// Returns whether the tool must stop.
    pub fn is_canceled(&self) -> bool {
        self.is_canceled.load(Ordering::Relaxed)
    }

    /// Stops the tool if the user canceled it. Call the function in each long loop.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::canceled`] if the user canceled the tool.
    pub fn check(&self) -> Result<(), Problem> {
        if self.is_canceled() {
            Err(Problem::canceled())
        } else {
            Ok(())
        }
    }

    /// Tells the window how much of the work is done. The window reads the last value
    /// several times per second.
    pub fn report(&self, progress: Progress) {
        *self.progress.lock().unwrap_or_else(PoisonError::into_inner) = Some(progress);
    }

    /// Returns the last progress.
    pub fn progress(&self) -> Option<Progress> {
        let progress = self.progress.lock().unwrap_or_else(PoisonError::into_inner);
        progress.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_copies_belong_to_one_run() {
        let control = Control::default();
        let copy = control.clone();
        assert!(copy.check().is_ok());
        assert_eq!(control.progress(), None);
        copy.report(Progress {
            done: 1,
            ..Progress::default()
        });
        assert_eq!(control.progress().unwrap().done, 1);
        control.cancel();
        assert!(copy.check().unwrap_err().is_canceled());
    }
}
