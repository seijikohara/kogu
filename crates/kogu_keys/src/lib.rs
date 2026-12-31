//! The tools for pairs of keys.

mod background;
mod bytes;
mod clock;
mod open_pgp;
mod pem;
mod random;
mod rsa_tool;
mod ssh_key;

use kogu_tool::Tool;

/// Returns the tools of the crate in the order of the sidebar.
pub fn tools() -> Vec<Box<dyn Tool>> {
    vec![
        Box::new(rsa_tool::Rsa),
        Box::new(ssh_key::SshKey),
        Box::new(open_pgp::OpenPgp),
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
