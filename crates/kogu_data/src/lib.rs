//! The tools for structured data.
//!
//! All modes of the tool use one model of a value, [`value::Node`]. It keeps the digits of a
//! number and the place in the source. The formatters of YAML, XML, and TOML do not use the
//! model, because it has no comments and no notations.

mod compare;
mod document;
mod examples;
mod format;
mod json;
mod modes;
mod output;
mod query;
mod recognize;
mod schema;
mod shape;
mod stack;
mod toml;
mod tool;
mod types;
mod value;
mod xml;
mod yaml;

use kogu_tool::Tool;

/// Returns the tools of the crate in the order of the sidebar.
pub fn tools() -> Vec<Box<dyn Tool>> {
    vec![Box::new(tool::StructuredData)]
}

#[cfg(test)]
mod tests;
