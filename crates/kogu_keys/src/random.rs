//! Random numbers for new keys.

use kogu_tool::Problem;
use rand::{
    SeedableRng as _,
    rngs::{StdRng, SysRng},
};

/// Creates a generator for keys. Its start value comes from macOS.
///
/// # Errors
///
/// Returns a problem if macOS returns no random numbers.
pub fn generator() -> Result<StdRng, Problem> {
    StdRng::try_from_rng(&mut SysRng).map_err(|_| {
        Problem::new("macOS returned no random numbers.").hint("Restart the Mac, and try again.")
    })
}
