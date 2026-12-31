//! The macOS functions that Kogu needs.
//!
//! This crate contains all calls to the frameworks of macOS and therefore all
//! `unsafe` code of the app. It does not depend on a user interface framework.

mod attributes;
mod clipboard;
mod defaults;
mod ending;
mod file_flags;
mod files;
mod flush;
mod image_file;
mod instance;
mod keyboard;
mod services;
mod termination;
mod window_frame;

use std::io;

pub use attributes::{
    check_removal, copy_access_list, copy_attributes, copy_metadata, remove_attribute,
};
pub use clipboard::copy_secret;
pub use defaults::{read_text, write_text};
pub use ending::{Ending, ending, jpeg_channels};
pub use file_flags::{set_file_flags, set_file_flags_at};
pub use files::{TrashFailure, file_from_url, is_package, move_to_trash, reveal_in_finder};
pub use flush::{flush, write_back};
pub use image_file::{ImageFailure, ImagePixels, color_profile, image_count, read_image};
pub use instance::show_earlier_instance;
pub use keyboard::{KeyPress, current_key};
pub use services::{Shared, provide_services};
pub use termination::ask_before_quit;
pub use window_frame::WindowFrame;

/// Reads the result of a function of the C library.
fn check(result: libc::c_int) -> io::Result<()> {
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}
