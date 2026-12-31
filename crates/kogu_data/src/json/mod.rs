//! JSON, and JSON with comments and trailing commas.

mod read;
mod serde;
mod write;

pub use read::{is_number, read};
pub use serde::to_value;
pub use write::{MAX_PREVIEW, preview, quote, write, write_list, write_source, write_to};

#[cfg(test)]
mod tests;
