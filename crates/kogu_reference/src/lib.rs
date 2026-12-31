//! The tools for addresses and codes of the network.

mod address;
mod ip_address;
mod list;
mod network;
mod purpose;
mod subnet;

use kogu_tool::Tool;

/// Returns the tools of the crate in the order of the sidebar.
pub fn tools() -> Vec<Box<dyn Tool>> {
    vec![Box::new(subnet::Subnet), Box::new(ip_address::IpAddress)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_tools_follow_the_rules() {
        kogu_tool::testing::check(&tools());
    }
}
