//! Random values from macOS.

use kogu_tool::Problem;

/// Fills the bytes with random values.
///
/// # Errors
///
/// Returns a problem if macOS returns no random values.
pub fn fill(bytes: &mut [u8]) -> Result<(), Problem> {
    getrandom::fill(bytes).map_err(|_| {
        Problem::new("macOS returned no random numbers.").hint("Restart the Mac, and try again.")
    })
}
