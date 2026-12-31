//! The window and its parts.

pub mod commands;
pub mod dialogs;
pub mod hex;
pub mod page;
pub mod palette;
pub(crate) mod repeats;
pub mod session;
pub mod shell;
pub mod sidebar;
pub mod start;
mod title_bar;
pub mod trail;

pub use page::Page;
pub use shell::{SAVE_STOP_LIMIT, Shell};
