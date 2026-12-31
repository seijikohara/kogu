//! Runs a calculation that cannot stop before its end.

use std::{
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::Duration,
};

use kogu_tool::{Control, Problem};

/// The time between two checks for a cancellation. A person does not notice the delay.
const INTERVAL: Duration = Duration::from_millis(50);

/// Runs `work` on its own thread, and returns its result.
///
/// The libraries for keys search for prime numbers without a way to stop. After a
/// cancellation, the thread continues to its end, and nobody receives its result.
///
/// # Errors
///
/// Returns a problem if the user cancels the tool, or if the calculation fails.
pub fn run<T: Send + 'static>(
    control: &Control,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, Problem> {
    control.check()?;
    let (sender, receiver) = mpsc::channel();
    thread::Builder::new()
        .name("kogu-keys".to_owned())
        .spawn(move || {
            // The receiver does not exist after a cancellation.
            let _ = sender.send(work());
        })
        .map_err(|error| Problem::new(format!("macOS started no thread. {error}.")))?;
    loop {
        match receiver.recv_timeout(INTERVAL) {
            Ok(result) => return Ok(result),
            Err(RecvTimeoutError::Timeout) => control.check()?,
            Err(RecvTimeoutError::Disconnected) => {
                return Err(Problem::new("The calculation with the key failed."));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    #[test]
    fn the_result_returns_from_the_thread() {
        assert_eq!(run(&Control::default(), || 2 + 2), Ok(4));
    }

    #[test]
    fn a_cancellation_does_not_wait_for_the_calculation() {
        let control = Control::default();
        let copy = control.clone();
        let start = Instant::now();
        let result = run(&control, move || {
            copy.cancel();
            thread::sleep(Duration::from_secs(5));
        });
        assert!(result.unwrap_err().is_canceled());
        assert!(start.elapsed() < Duration::from_secs(4));
    }

    #[test]
    fn a_canceled_tool_starts_no_calculation() {
        let control = Control::default();
        control.cancel();
        let result = run(&control, || panic!("the calculation started"));
        assert!(result.unwrap_err().is_canceled());
    }
}
