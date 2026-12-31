//! JSON, and JSON with comments and trailing commas.

mod read;
mod write;

pub use read::{is_number, read};
pub use write::{preview, quote, write, write_list, write_source, write_to};

#[cfg(test)]
mod tests;
