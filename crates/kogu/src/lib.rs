//! The Kogu user interface.
#![allow(
    missing_docs,
    missing_debug_implementations,
    reason = "the library exists only for the app and its tests"
)]

use kogu_tool::Tool;

/// Returns all tools in the order of the sidebar.
pub fn tools() -> Vec<Box<dyn Tool>> {
    let mut tools: Vec<Box<dyn Tool>> = [
        kogu_data::tools(),
        kogu_table::tools(),
        kogu_encode::tools(),
        kogu_text::tools(),
        kogu_security::tools(),
        kogu_keys::tools(),
        kogu_numbers::tools(),
        kogu_network::tools(),
        kogu_reference::tools(),
        kogu_files::tools(),
        kogu_images::tools(),
    ]
    .into_iter()
    .flatten()
    .collect();
    // The sort is stable, so the order inside a group stays.
    tools.sort_by_key(|tool| tool.info().group);
    tools
}

/// Runs the app until the user closes its window.
pub fn run() {}
