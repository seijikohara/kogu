//! TOML 1.1.

mod format;
mod read;
mod write;

pub use format::{format, has_comments};
use read::problem;
pub use read::read;
pub use write::{Adapted, adapt, write};

#[cfg(test)]
mod tests;
