//! YAML 1.2 with the core schema, and with the merge keys of YAML 1.1.

mod build;
mod inspect;
mod problem;
mod resolve;
mod scalar;
mod tree;
mod write;

pub use build::from_nodes;
pub use inspect::{inspect, sort};
pub use resolve::{Traits, resolve_all};
pub use scalar::{decimal, quote, whole};
pub use tree::{Stream, read};
pub use write::write;

#[cfg(test)]
mod tests;
