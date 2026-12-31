//! XML 1.0.

mod compare;
mod format;
mod tree;
mod value;

pub use compare::{compare, has_same_doctype, has_same_instructions};
pub use format::{format, inline};
pub use tree::{
    Attribute, Tree, XmlKind, decode_attribute, is_name_part, is_name_start, normalize_lines, read,
};
pub use value::{Lost, to_node, write};

#[cfg(test)]
mod tests;
