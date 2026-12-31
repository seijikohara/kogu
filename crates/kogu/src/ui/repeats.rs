//! The repeats of a key that the user holds.
//!
//! macOS repeats a key until the user releases it. A key that moved the focus into a field must
//! not change the text of the field, or start the tool.

use gpui_kit::{
    App, FocusHandle, Global, InteractiveElement, KeyDownEvent, KeyUpEvent, KeystrokeEvent, Window,
    component::WindowExt as _,
};

#[derive(Default)]
struct Press {
    /// The last pressed key, and the focus at the time. A key with a command is absent.
    key: Option<(String, Option<FocusHandle>)>,
    is_return_down: bool,
    /// Whether Return is still down after it moved the focus.
    has_moved: bool,
}

impl Global for Press {}

/// Drops the repeats of Return before a field gets them as a command.
pub fn init(cx: &mut App) {
    cx.intercept_keystrokes(on_keystroke).detach();
}

/// Follows the keys in an element, and drops the repeats of a key that the user pressed at
/// another focus.
///
/// ⌘N moves the focus into a field. If the user releases ⌘ first, macOS repeats the letter N.
pub fn watch<E: InteractiveElement>(element: E) -> E {
    element
        .capture_key_down(on_key_down)
        .capture_key_up(on_key_up)
        .capture_any_mouse_down(|_, _, cx| {
            // A press without a release belongs to an element that disappeared.
            let press = cx.default_global::<Press>();
            press.is_return_down = false;
            press.has_moved = false;
        })
}

/// Tells that the focus moved. If Return is down, its repeats have no effect.
pub fn move_focus(cx: &mut App) {
    let press = cx.default_global::<Press>();
    press.has_moved = press.is_return_down;
}

fn on_keystroke(event: &KeystrokeEvent, window: &mut Window, cx: &mut App) {
    let key = &event.keystroke;
    let is_return = key.key == "enter" && !key.modifiers.platform;
    let press = cx.default_global::<Press>();
    press.is_return_down = is_return;
    press.has_moved &= is_return;
    if press.has_moved && window.has_focused_input(cx) {
        cx.stop_propagation();
    }
}

fn on_key_down(event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
    let key = Some((event.keystroke.key.clone(), window.focused(cx)));
    let press = cx.default_global::<Press>();
    if !event.is_held {
        press.key = key;
    } else if press.key != key && window.has_focused_input(cx) {
        window.prevent_default();
        cx.stop_propagation();
    }
}

fn on_key_up(event: &KeyUpEvent, _: &mut Window, cx: &mut App) {
    let press = cx.default_global::<Press>();
    if event.keystroke.key == "enter" {
        press.is_return_down = false;
        press.has_moved = false;
    }
    // The user can press the next key before the release of the previous key.
    if (press.key.as_ref()).is_some_and(|(key, _)| *key == event.keystroke.key) {
        press.key = None;
    }
}
