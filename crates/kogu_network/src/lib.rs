//! The tools for requests and connections.

mod connect;
mod content;
mod http;
mod json;
mod runtime;
mod shell;
#[cfg(test)]
mod testing;
mod trust;

use kogu_tool::Tool;

/// Returns the tools of the crate in the order of the sidebar.
pub fn tools() -> Vec<Box<dyn Tool>> {
    vec![Box::new(http::Http)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_tools_follow_the_rules() {
        kogu_tool::testing::check(&tools());
    }
}
