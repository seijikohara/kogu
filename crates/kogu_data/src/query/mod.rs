//! The languages for queries.

pub mod jq;
pub mod jsonpath;
pub mod xpath;

use kogu_tool::Problem;

/// The highest number of bytes in a query. The parsers of the languages call themselves for
/// each level of parentheses, so the limit protects the stack.
pub const MAX_QUERY: usize = 10_000;

/// The field with the query.
pub const QUERY: &str = "query";

/// Creates a problem at a place in the query.
pub fn problem(message: impl Into<String>) -> Problem {
    Problem::new(message).in_field(QUERY)
}
