//! The key that AppKit handles now.
//!
//! GPUI 0.3 runs a command without the information whether the key repeats. It also marks
//! no repeat if the text input of macOS returns the key to the app.

use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSEventType};

/// A press of a key, or a repeat while the key stays down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyPress {
    /// The place of the key on the keyboard. The modifiers do not change the code.
    pub code: u16,
    /// Whether macOS repeats a key that the user holds.
    pub is_repeat: bool,
}

/// Returns the key that AppKit handles now.
///
/// The result is `None` during another event, such as a click or the release of a key, and
/// outside the main thread.
pub fn current_key() -> Option<KeyPress> {
    let app = NSApplication::sharedApplication(MainThreadMarker::new()?);
    let event = app.currentEvent()?;
    // AppKit raises an exception if the code asks another event for a repeat.
    (event.r#type() == NSEventType::KeyDown).then(|| KeyPress {
        code: event.keyCode(),
        is_repeat: event.isARepeat(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_thread_has_no_key() {
        assert_eq!(current_key(), None);
    }
}
