//! JSON, and JSON with comments and trailing commas.

mod read;
mod write;

pub use read::{Json, is_number, read};
pub use write::{quote, write, write_source};

#[cfg(test)]
mod tests;
