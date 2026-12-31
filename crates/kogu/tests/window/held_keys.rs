//! A key that stays down after it moved the focus into a field.
//!
//! macOS repeats a key until the user releases it. The repeats must not change the values.

use std::cell::Cell;

use gpui_kit::{ClipboardItem, KeyDownEvent, KeyUpEvent, Keystroke, PlatformInput, Role};
use kogu::ui::repeats::Keyboard;
use kogu_macos::KeyPress;

use super::*;

const REPEATS: usize = 3;

thread_local! {
    /// The key that the window gets now.
    static KEY: Cell<Option<KeyPress>> = const { Cell::new(None) };
}

/// Returns a number for the place of a key. The modifiers do not change the place.
fn code_of(key: &str) -> u16 {
    let name = key.trim_start_matches("cmd-");
    // Both characters belong to one key.
    let name = if name == "+" { "=" } else { name };
    name.bytes().map(u16::from).sum()
}

impl Desk<'_> {
    /// Holds a key until it repeats, and releases it. As in macOS, the user releases Command
    /// before the letter, so the repeats have no Command.
    fn hold(&mut self, key: &'static str) {
        self.press_down(key, false);
        self.repeat(key.trim_start_matches("cmd-"));
        self.release(key);
    }

    /// Repeats a key without its first press.
    pub(super) fn repeat(&mut self, key: &'static str) {
        for _ in 0..REPEATS {
            self.press_down(key, true);
        }
    }

    fn release(&mut self, key: &'static str) {
        let keystroke = Keystroke::parse(key.trim_start_matches("cmd-")).unwrap();
        self.act(|window, cx| {
            window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
        });
    }

    /// Sends a key. As in macOS, the input with the focus gets the text of an unused key.
    pub(super) fn press_down(&mut self, key: &'static str, is_held: bool) {
        let mut keystroke = Keystroke::parse(key).unwrap();
        if !keystroke.modifiers.platform && keystroke.key.chars().count() == 1 {
            keystroke.key_char = Some(keystroke.key.clone());
        }
        let text = keystroke.key_char.clone();
        let event = KeyDownEvent {
            keystroke,
            is_held,
            prefer_character_input: false,
        };
        KEY.set(Some(KeyPress {
            code: code_of(key),
            is_repeat: is_held,
        }));
        self.act(|window, cx| {
            cx.set_global(Keyboard(|| KEY.get()));
            let result = window.dispatch_event(PlatformInput::KeyDown(event), cx);
            if let Some(text) = text.filter(|_| result.propagate) {
                window.input(&text, cx);
            }
        });
        KEY.set(None);
    }

    /// Returns the text of the field with the focus.
    fn field(&mut self) -> String {
        self.act(|window, cx| {
            let input = window.focused_input(cx).expect("a field has the focus");
            input.clone().value(cx).to_string()
        })
    }

    /// Returns how often the tool `dice` ran.
    fn throws(&mut self) -> usize {
        self.fact("Throw").unwrap().parse().unwrap()
    }
}

#[gpui_kit::test]
fn a_held_run_key_runs_the_tool_once(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("dice");
    // Return runs the tool from a field with one line.
    for key in ["cmd-enter", "enter"] {
        let before = desk.throws();
        desk.press_down(key, false);
        desk.repeat(key);
        assert_eq!(desk.throws(), before + 1, "{key}");
        desk.release(key);
        desk.hold(key);
        assert_eq!(desk.throws(), before + 2, "the second press of {key}");
    }
}

#[gpui_kit::test]
fn a_held_run_key_adds_no_line(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("letters");
    desk.hold("cmd-enter");
    assert_eq!(desk.field(), "");
    desk.press("enter");
    assert_eq!(desk.field(), "\n");
}

#[gpui_kit::test]
fn a_held_return_in_the_list_of_the_commands_runs_the_command_only(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    for (name, throws, size) in [("Larger text", 0, 1), ("Run", 1, 0)] {
        desk.open("dice");
        let (before, text_size) = (desk.throws(), desk.settings().text_size);
        desk.press("cmd-k");
        desk.write(name);
        desk.hold("enter");
        assert!(!desk.has_dialog());
        assert_eq!(desk.throws(), before + throws, "{name}");
        assert_eq!(desk.settings().text_size, text_size + size, "{name}");
    }
    desk.open("letters");
    desk.press("cmd-k");
    desk.write("Larger text");
    desk.hold("enter");
    assert_eq!(desk.field(), "");
}

#[gpui_kit::test]
fn a_held_key_does_not_press_the_button_that_gets_the_focus(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("dice");
    while desk.start(|window, _| window.find("run").focused()) != Some(true) {
        desk.press("tab");
    }
    let before = desk.throws();
    desk.press("cmd-k");
    desk.write("Larger text");
    desk.hold("enter");
    assert_eq!(desk.throws(), before);
    // The user releases Command before Return.
    desk.hold("cmd-enter");
    assert_eq!(desk.throws(), before + 1);
    desk.press("enter");
    assert_eq!(desk.throws(), before + 2);
}

#[gpui_kit::test]
fn a_held_command_types_no_letter_into_a_dialog(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    for key in ["cmd-,", "cmd-k"] {
        desk.hold(key);
        assert!(desk.has_dialog(), "{key}");
        assert_eq!(desk.field(), "", "{key}");
        desk.press("escape");
        assert!(!desk.has_dialog(), "{key}");
    }
}

#[gpui_kit::test]
fn a_held_command_types_no_letter_into_its_own_field(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("letters");
    // Without Shift, the key has another character.
    desk.press_down("cmd-+", false);
    desk.repeat("cmd-+");
    desk.repeat("=");
    assert_eq!(desk.field(), "");
    assert_eq!(desk.settings().text_size, 22, "the command repeats");
}

#[gpui_kit::test]
fn a_held_command_changes_no_bytes(cx: &mut TestAppContext) {
    let (mut desk, _folder, _path) = Desk::hex(cx, b"0123456789");
    // The characters accept each letter.
    desk.press("tab");
    desk.hold("cmd-s");
    assert_eq!(desk.bytes(), b"0123456789");
    desk.hold("s");
    assert_eq!(desk.bytes(), b"ssss456789");
}

#[gpui_kit::test]
fn a_held_key_repeats_in_its_field(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("letters");
    desk.hold("a");
    assert_eq!(desk.field(), "aaaa");
    desk.hold("enter");
    assert_eq!(desk.field(), "aaaa\n\n\n\n");
    desk.hold("backspace");
    assert_eq!(desk.field(), "aaaa");
    desk.hold("left");
    desk.hold("b");
    assert_eq!(desk.field(), "bbbbaaaa");
    desk.cx
        .write_to_clipboard(ClipboardItem::new_string("xy".to_owned()));
    desk.press_down("cmd-v", false);
    desk.repeat("cmd-v");
    assert_eq!(desk.field(), "bbbbxyxyxyxyaaaa");
    // The input method of a language gets the first press before the window.
    desk.repeat("backspace");
    assert_eq!(desk.field(), "bbbbxyxyxaaaa");
}

#[gpui_kit::test]
fn a_held_tab_moves_through_the_controls(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("dice");
    desk.press_down("tab", false);
    let mut focus = desk.start(|window, cx| window.focused(cx));
    for _ in 0..REPEATS {
        desk.press_down("tab", true);
        let next = desk.start(|window, cx| window.focused(cx));
        assert_ne!(next, focus);
        focus = next;
    }
}

#[gpui_kit::test]
fn a_held_return_in_the_list_of_the_tools_opens_the_tool_only(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.press("cmd-k");
    desk.write("letters");
    desk.hold("enter");
    assert_eq!(desk.tool(), Some("letters"));
    assert_eq!(desk.input().text("source"), "");
    // The next press belongs to the field.
    desk.write("a");
    desk.press("enter");
    assert_eq!(desk.input().text("source"), "a\n");
}

#[gpui_kit::test]
fn a_held_return_on_the_start_page_opens_the_tool_only(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.write("ruler");
    desk.hold("enter");
    assert_eq!(desk.tool(), Some("letters"));
    assert_eq!(desk.input().text("source"), "ruler");

    // Return in a field with one line runs the tool, which contacts a server.
    desk.press("cmd-n");
    desk.write("example.com");
    desk.hold("enter");
    assert_eq!(desk.tool(), Some("lookup"));
    assert_eq!(desk.outcome(), Outcome::Nothing);
    desk.press("enter");
    assert_ne!(desk.outcome(), Outcome::Nothing);
}

#[gpui_kit::test]
fn a_held_command_types_no_letter_into_the_field(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("letters");
    desk.hold("cmd-n");
    assert_eq!(desk.tool(), None);
    assert_eq!(desk.field(), "");
}

#[gpui_kit::test]
fn a_held_return_does_not_close_the_dialog_that_it_opened(cx: &mut TestAppContext) {
    for name in ["Keyboard shortcuts", "Settings", "About Kogu"] {
        let mut desk = Desk::new(cx);
        desk.press("cmd-k");
        desk.write(name);
        desk.hold("enter");
        assert!(desk.has_dialog(), "{name}");
        desk.press("escape");
        assert!(!desk.has_dialog(), "{name}");
    }
}

#[gpui_kit::test]
fn a_held_return_does_not_answer_the_question_that_it_opened(cx: &mut TestAppContext) {
    let (mut desk, _folder, _path) = Desk::hex(cx, b"0123456789");
    desk.press("a");
    desk.write("a");
    desk.press("cmd-k");
    desk.write("close window");
    desk.hold("enter");
    let has_question = desk.start(|window, _| window.try_find("perform").is_some());
    assert!(has_question);
    desk.press("enter");
    assert!(!desk.has_dialog(), "the next press selects Cancel");
}

#[gpui_kit::test]
fn a_held_key_on_a_menu_button_opens_the_menu_only(cx: &mut TestAppContext) {
    for key in ["enter", "space"] {
        let mut desk = Desk::with(kogu::tools(), Values::default(), cx);
        desk.open("table");
        desk.press("alt-cmd-e");
        let menu = desk.start(|window, _| {
            let label = window
                .within(("section", 0_usize))
                .find("formats")
                .label()
                .map(str::to_owned);
            label.expect("the button has a name")
        });
        desk.tab_to(&menu);
        desk.hold(key);
        let items = desk.start(|window, _| window.find_all_by_role(Role::MenuItem).len());
        assert_eq!(items, 2, "{key}");
        assert_eq!(desk.notices(), 0, "{key}");
    }
}
