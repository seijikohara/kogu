//! The result of a tool in the window.
#![allow(
    missing_docs,
    missing_debug_implementations,
    reason = "the library exists only for the app and its tests"
)]

mod actions;
mod disk;
mod parts;
mod section;
mod view;

pub use actions::SecretClipboard;
pub use view::{ReportEvent, ReportView};
