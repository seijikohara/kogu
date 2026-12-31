//! The tools for requests and connections.

mod address;
mod connect;
mod content;
mod dns;
mod http;
mod json;
mod runtime;
mod shell;
#[cfg(test)]
mod testing;
mod tls;
mod trust;
mod webhook;
mod websocket;

use kogu_tool::Tool;

/// Returns the tools of the crate in the order of the sidebar.
pub fn tools() -> Vec<Box<dyn Tool>> {
    vec![
        Box::new(http::Http),
        Box::new(websocket::WebSocket),
        Box::new(webhook::Webhook),
        Box::new(dns::Dns),
        Box::new(tls::Tls),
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
