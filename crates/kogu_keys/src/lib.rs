//! The tools for pairs of keys.

mod background;
mod bytes;
mod pem;
mod random;
mod rsa_tool;

use kogu_tool::Tool;

/// Returns the tools of the crate in the order of the sidebar.
pub fn tools() -> Vec<Box<dyn Tool>> {
    vec![Box::new(rsa_tool::Rsa)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_tools_follow_the_rules() {
        kogu_tool::testing::check(&tools());
    }
}
