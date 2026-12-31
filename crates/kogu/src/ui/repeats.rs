//! The repeats of a key that the user holds.
//!
//! macOS repeats a key until the user releases it. Two rules apply to the repeats:
//!
//! 1. A repeat does not run a tool.
//! 2. A repeat changes a text only in the field of the first press, and only with the same
//!    modifiers. ⌘N moves the focus into a field. If the user releases ⌘ first, macOS repeats
//!    the letter N.

use gpui_kit::{
    App, FocusHandle, Global, Keystroke, KeystrokeEvent, Modifiers, Window,
    component::WindowExt as _,
};
use kogu_macos::KeyPress;

/// Reads the key that macOS handles now. The tests replace the function. Without the value,
/// the app asks AppKit.
///
/// GPUI tells a command nothing about its key, and its events mark no repeat if the text
/// input of macOS returns the key.
#[derive(Clone, Copy)]
pub struct Keyboard(pub fn() -> Option<KeyPress>);

impl Global for Keyboard {}

/// The last key that the user pressed.
struct Press {
    code: Option<u16>,
    modifiers: Modifiers,
    focus: Option<FocusHandle>,
}

#[derive(Default)]
struct LastPress(Option<Press>);

impl Global for LastPress {}

/// Follows all keys of the app. The function gets a key before its command runs. If it stops
/// a key, macOS does not send the key to the text input.
pub fn init(cx: &mut App) {
    cx.intercept_keystrokes(on_keystroke).detach();
}

/// Returns whether the app handles a repeat of a key now. A click is never a repeat.
pub fn is_repeat(cx: &App) -> bool {
    current_key(cx).is_some_and(|key| key.is_repeat)
}

fn current_key(cx: &App) -> Option<KeyPress> {
    match cx.try_global::<Keyboard>() {
        Some(Keyboard(read)) => read(),
        None => kogu_macos::current_key(),
    }
}

fn on_keystroke(event: &KeystrokeEvent, window: &mut Window, cx: &mut App) {
    let keystroke = &event.keystroke;
    if keystroke.is_modifier_key() {
        return;
    }
    let key = current_key(cx);
    let (code, modifiers) = (key.map(|key| key.code), keystroke.modifiers);
    let focus = window.focused(cx);
    if !key.is_some_and(|key| key.is_repeat) {
        let press = Press {
            code,
            modifiers,
            focus,
        };
        cx.set_global(LastPress(Some(press)));
        return;
    }
    // An input method for a language can use the first press before the app gets it. The last
    // press then belongs to another key.
    let press = cx.default_global::<LastPress>().0.as_ref();
    let is_other = press.is_some_and(|press| {
        press.code == code && (press.focus != focus || press.modifiers != modifiers)
    });
    if is_other && acts_on_focus(keystroke, window, cx) {
        cx.stop_propagation();
    }
}

/// Returns whether a key changes a text or presses a button at the focus. A held Tab or arrow
/// key only moves, and a held command such as ⌘G continues outside a field.
fn acts_on_focus(key: &Keystroke, window: &mut Window, cx: &mut App) -> bool {
    let only_moves = matches!(
        key.key.as_str(),
        "tab"
            | "up"
            | "down"
            | "left"
            | "right"
            | "home"
            | "end"
            | "pageup"
            | "pagedown"
            | "escape"
    );
    let is_command = key.modifiers.platform || key.modifiers.control;
    !only_moves && (!is_command || window.has_focused_input(cx))
}
