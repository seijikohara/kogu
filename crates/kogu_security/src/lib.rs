//! The tools for tokens, certificates, checksums, and passwords.

mod bytes;
mod clock;
mod jwt;
mod keys;
mod pem;

use kogu_tool::Tool;

/// Returns the tools of the crate in the order of the sidebar.
pub fn tools() -> Vec<Box<dyn Tool>> {
    vec![Box::new(jwt::Jwt)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_tools_follow_the_rules() {
        kogu_tool::testing::check(&tools());
    }
}
