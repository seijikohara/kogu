//! The size and the position of the window between two starts of the app.
//!
//! AppKit can also store the frame of a window. If a display other than the main
//! display shows the menu bar, AppKit does not recognize that display at the
//! next start and moves the window to the main display.

use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{NSScreen, NSView, NSWindow};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::{read_text, write_text};

/// The height of the part of a window that moves it.
const TITLE_BAR_HEIGHT: f64 = 44.;
/// The visible width of the title bar that the pointer needs to move a window.
const REACHABLE_WIDTH: f64 = 100.;

/// The AppKit window behind a window of the user interface framework.
///
/// AppKit reports each change to the framework immediately. Call
/// [`Self::restore`] and [`Self::show`] only while the framework does not update
/// the app, for example in a spawned task.
#[derive(Debug)]
pub struct WindowFrame {
    window: Retained<NSWindow>,
    main_thread: MainThreadMarker,
}

impl WindowFrame {
    /// The name of the frame in the user defaults.
    pub const KEY: &str = "WindowFrame";

    /// Returns `None` if `window` has no AppKit window, for example in a test.
    pub fn new(window: &impl HasWindowHandle) -> Option<Self> {
        let main_thread = MainThreadMarker::new()?;
        let RawWindowHandle::AppKit(handle) = window.window_handle().ok()?.as_raw() else {
            return None;
        };
        // SAFETY: The handle contains a pointer to the view of an open window.
        // This code runs on the main thread, which owns the view.
        let view = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
        Some(Self {
            window: view.window()?,
            main_thread,
        })
    }

    /// Writes the frame to the user defaults.
    pub fn save(&self) {
        let NSRect { origin, size } = self.window.frame();
        let values = [origin.x, origin.y, size.width, size.height];
        write_text(Self::KEY, &values.map(|value| value.to_string()).join(" "));
    }

    /// Returns the window to the saved frame. The window keeps its current frame
    /// if no display shows the saved title bar. `minimum` is the smallest width
    /// and the smallest height.
    pub fn restore(&self, minimum: (f64, f64)) {
        let displays: Vec<NSRect> = NSScreen::screens(self.main_thread)
            .iter()
            .map(|screen| screen.visibleFrame())
            .collect();
        let saved = read_text(Self::KEY)
            .and_then(|text| parse_frame(&text, minimum))
            .filter(|&frame| shows_title_bar(frame, &displays));
        if let Some(frame) = saved {
            self.window.setFrame_display(frame, true);
        }
    }

    /// Shows the window in front of all others.
    pub fn show(&self) {
        self.window.makeKeyAndOrderFront(None);
    }
}

/// Reads the position and the size from four numbers.
fn parse_frame(text: &str, minimum: (f64, f64)) -> Option<NSRect> {
    let numbers: Vec<f64> = text
        .split(' ')
        .map(|number| {
            number
                .parse()
                .ok()
                .filter(|number: &f64| number.is_finite())
        })
        .collect::<Option<_>>()?;
    let [x, y, width, height] = numbers[..] else {
        return None;
    };
    let size = NSSize::new(width.max(minimum.0), height.max(minimum.1));
    Some(NSRect::new(NSPoint::new(x, y), size))
}

/// Returns whether a display shows a part of the title bar that is large enough
/// to move the window.
fn shows_title_bar(frame: NSRect, displays: &[NSRect]) -> bool {
    let left = frame.origin.x;
    let right = left + frame.size.width;
    let top = frame.origin.y + frame.size.height;
    displays.iter().any(|display| {
        let visible_width =
            right.min(display.origin.x + display.size.width) - left.max(display.origin.x);
        visible_width >= REACHABLE_WIDTH
            && top - TITLE_BAR_HEIGHT >= display.origin.y
            && top - TITLE_BAR_HEIGHT / 2. <= display.origin.y + display.size.height
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINIMUM: (f64, f64) = (960., 600.);

    fn rect(x: f64, y: f64, width: f64, height: f64) -> NSRect {
        NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
    }

    #[test]
    fn reads_a_saved_frame() {
        assert_eq!(
            parse_frame("-3000 660.5 1700 1000", MINIMUM),
            Some(rect(-3_000., 660.5, 1_700., 1_000.))
        );
        assert_eq!(
            parse_frame("0 0 1 1", MINIMUM),
            Some(rect(0., 0., 960., 600.))
        );
        for text in ["", "1 2 3", "1 2 3 4 5", "1 2 3 x", "NaN 2 3 4"] {
            assert_eq!(parse_frame(text, MINIMUM), None, "{text}");
        }
    }

    #[test]
    fn a_window_needs_a_visible_title_bar() {
        let displays = [rect(0., 0., 1_920., 1_050.), rect(1_920., 0., 1_280., 800.)];
        let is_visible = |x, y| shows_title_bar(rect(x, y, 1_000., 700.), &displays);
        assert!(is_visible(0., 0.));
        assert!(is_visible(1_500., 100.));
        assert!(is_visible(3_000., 0.));
        // The body can leave the display, but the title bar cannot.
        assert!(is_visible(0., -600.));
        assert!(!is_visible(0., -690.));
        assert!(!is_visible(0., 500.));
        assert!(!is_visible(-950., 0.));
        assert!(!is_visible(3_150., 0.));
    }
}
