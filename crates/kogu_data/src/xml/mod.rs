//! XML 1.0.

mod format;
mod tree;
mod value;

pub use format::{format, inline};
pub use tree::{
    Attribute, Tree, XmlKind, decode, is_name_part, is_name_start, normalize_lines, read,
};
pub use value::{Lost, to_node, write};

#[cfg(test)]
mod tests;
