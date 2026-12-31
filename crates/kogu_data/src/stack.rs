//! Runs a function with enough stack for deep values.

use std::thread;

use kogu_tool::Problem;

/// The size of the stack in bytes. The threads of the window have 512 KB, and a value with
/// 256 levels needs more. The system assigns the memory only after its first use.
pub const STACK_SIZE: usize = 256 * 1024 * 1024;

/// Runs a function on its own thread, and waits for the result.
///
/// # Errors
///
/// Returns the problem of the function, or a problem if the thread cannot start.
pub fn with_large_stack<T: Send>(
    function: impl FnOnce() -> Result<T, Problem> + Send,
) -> Result<T, Problem> {
    thread::scope(|scope| {
        let thread = thread::Builder::new()
            .name("structured data".to_owned())
            .stack_size(STACK_SIZE)
            .spawn_scoped(scope, function)
            .map_err(|_| {
                Problem::new("macOS did not start another thread for Kogu.")
                    .hint("Close other apps, and try again.")
            })?;
        match thread.join() {
            Ok(result) => result,
            Err(panic) => std::panic::resume_unwind(panic),
        }
    })
}
