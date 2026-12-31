//! The tools for tokens, certificates, checksums, and passwords.

mod bytes;
mod certificate;
mod clock;
mod hash;
mod jwt;
mod keys;
mod password;
mod password_hash;
mod pem;
mod random;

use kogu_tool::Tool;

pub use certificate::certificate_report;

/// Returns the tools of the crate in the order of the sidebar.
pub fn tools() -> Vec<Box<dyn Tool>> {
    vec![
        Box::new(jwt::Jwt),
        Box::new(certificate::Certificate),
        Box::new(hash::Hash),
        Box::new(password_hash::PasswordHash),
        Box::new(password::Password),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_tools_follow_the_rules() {
        kogu_tool::testing::check(&tools());
    }
}
