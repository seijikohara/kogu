//! A key that stays down after it moved the focus into a field.
//!
//! macOS repeats a key until the user releases it. The repeats must not change the values.

use gpui_kit::{KeyDownEvent, KeyUpEvent, Keystroke, PlatformInput, Role};

use super::*;

const REPEATS: usize = 3;

impl Desk<'_> {
    /// Holds a key until it repeats, and releases it. As in macOS, the user releases Command
    /// before the letter, so the repeats have no Command.
    fn hold(&mut self, key: &'static str) {
        self.press_down(key, false);
        for _ in 0..REPEATS {
            self.press_down(key.trim_start_matches("cmd-"), true);
        }
        let keystroke = Keystroke::parse(key.trim_start_matches("cmd-")).unwrap();
        self.act(|window, cx| {
            window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
        });
    }

    /// Sends a key. As in macOS, the input with the focus gets the text of an unused key.
    fn press_down(&mut self, key: &'static str, is_held: bool) {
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
        self.act(|window, cx| {
            let result = window.dispatch_event(PlatformInput::KeyDown(event), cx);
            if let Some(text) = text.filter(|_| result.propagate) {
                window.input(&text, cx);
            }
        });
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
    let text = desk.act(|window, cx| {
        let input = window.focused_input(cx).expect("the field has the focus");
        input.clone().value(cx).to_string()
    });
    assert_eq!(text, "");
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
