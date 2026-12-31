//! The threads for the network. All tools of the crate share them.

use std::{future::Future, io, sync::OnceLock, time::Duration};

use kogu_tool::{Control, Problem, format};
use tokio::{
    runtime::{Builder, Runtime},
    time::Instant,
};

/// The number of threads. The tools wait most of the time, so two threads are sufficient
/// for all connections.
const THREADS: usize = 2;
/// The time between two looks at the button that cancels a tool.
const CANCEL_INTERVAL: Duration = Duration::from_millis(50);

/// Returns the shared threads. The first call starts them.
///
/// # Errors
///
/// Returns a problem if macOS gives no thread to the app.
pub fn runtime() -> Result<&'static Runtime, Problem> {
    static RUNTIME: OnceLock<io::Result<Runtime>> = OnceLock::new();
    let runtime = RUNTIME.get_or_init(|| {
        Builder::new_multi_thread()
            .worker_threads(THREADS)
            .thread_name("kogu-network")
            .enable_all()
            .build()
    });
    runtime.as_ref().map_err(|error| {
        Problem::new(format!(
            "Kogu could not start its network threads. {error}."
        ))
        .hint("Close other apps, and start Kogu again.")
    })
}

/// Runs a future until its end. A canceled tool drops the future, which closes the
/// connections.
///
/// # Errors
///
/// Returns the problem of the future, or [`Problem::canceled`].
pub fn run<T>(
    control: &Control,
    future: impl Future<Output = Result<T, Problem>>,
) -> Result<T, Problem> {
    control.check()?;
    runtime()?.block_on(async {
        tokio::select! {
            result = future => result,
            () = canceled(control) => Err(Problem::canceled()),
        }
    })
}

async fn canceled(control: &Control) {
    while !control.is_canceled() {
        tokio::time::sleep(CANCEL_INTERVAL).await;
    }
}

/// The time limit of a complete request.
#[derive(Clone, Copy, Debug)]
pub struct Deadline {
    end: Instant,
    limit: Duration,
}

impl Deadline {
    /// Creates a limit that starts now.
    pub fn new(limit: Duration) -> Self {
        Self {
            end: Instant::now() + limit,
            limit,
        }
    }

    /// Waits for a future. The action completes the sentence `Kogu could not …`.
    ///
    /// # Errors
    ///
    /// Returns a problem after the end of the limit.
    pub async fn wait<T>(
        &self,
        action: &str,
        future: impl Future<Output = T>,
    ) -> Result<T, Problem> {
        tokio::time::timeout_at(self.end, future)
            .await
            .map_err(|_| {
                let limit = format::duration(self.limit);
                Problem::new(format!("Kogu could not {action} within {limit}."))
                    .hint("Check whether the server runs, and try again.")
            })
    }
}

#[cfg(test)]
mod tests {
    use std::{future::pending, thread};

    use super::*;

    #[test]
    fn a_canceled_tool_stops_a_future_without_an_end() {
        let control = Control::default();
        let copy = control.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(20));
            copy.cancel();
        });
        let result: Result<(), _> = run(&control, pending());
        assert!(result.unwrap_err().is_canceled());
    }

    #[test]
    fn a_limit_names_the_action() {
        let result: Result<(), _> = run(&Control::default(), async {
            let deadline = Deadline::new(Duration::from_millis(5));
            deadline.wait("connect to example.com", pending()).await
        });
        assert_eq!(
            result.unwrap_err().message,
            "Kogu could not connect to example.com within 5 ms."
        );
    }
}
