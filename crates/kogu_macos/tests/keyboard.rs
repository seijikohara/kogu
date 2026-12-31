//! Checks that `current_key` reads the event that AppKit handles.
//!
//! AppKit needs the main thread, which the test harness of Rust does not offer.
//! The test therefore has its own `main`. It shows no window and no icon, and its events
//! stay in the queue of the test.

use kogu_macos::{KeyPress, current_key};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSEvent, NSEventMask, NSEventModifierFlags, NSEventType};
use objc2_foundation::{NSDefaultRunLoopMode, NSPoint, NSString};

const RETURN: u16 = 36;

fn main() {
    let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
    assert_eq!(current_key(), None, "there is no event");
    for is_repeat in [false, true] {
        handle(&app, NSEventType::KeyDown, is_repeat);
        let expected = KeyPress {
            code: RETURN,
            is_repeat,
        };
        assert_eq!(current_key(), Some(expected));
    }
    handle(&app, NSEventType::KeyUp, false);
    assert_eq!(current_key(), None, "the user released the key");
    // The question for a repeat would raise an exception.
    handle(&app, NSEventType::FlagsChanged, false);
    assert_eq!(current_key(), None, "the user pressed a modifier");
}

/// Sends an event through the queue, so AppKit makes it the current one.
fn handle(app: &NSApplication, kind: NSEventType, is_repeat: bool) {
    let text = NSString::from_str("\r");
    let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
        kind,
        NSPoint::ZERO,
        NSEventModifierFlags::empty(),
        0.,
        0,
        None,
        &text,
        &text,
        is_repeat,
        RETURN,
    );
    app.postEvent_atStart(&event.unwrap(), true);
    // SAFETY: AppKit exports the name of the mode as a constant.
    let mode = unsafe { NSDefaultRunLoopMode };
    let mask = NSEventMask::KeyDown | NSEventMask::KeyUp | NSEventMask::FlagsChanged;
    let next = app.nextEventMatchingMask_untilDate_inMode_dequeue(mask, None, mode, true);
    assert_eq!(next.map(|event| event.r#type()), Some(kind));
}
