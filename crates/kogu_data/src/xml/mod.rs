//! XML 1.0.

mod format;
mod tree;
mod value;

pub use format::{format, inline};
pub use tree::{Attribute, Tree, XmlKind, decode, read};
pub use value::{Changed, Lost, to_node, write};

#[cfg(test)]
mod tests;
