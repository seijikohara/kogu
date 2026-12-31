//! The command that finds something in the result of a tool.

use gpui_kit::test::TestQueryExt as _;
use kogu::actions::Find;

use super::*;

impl Desk<'_> {
    /// Returns whether macOS enables the item of the menu.
    fn enables_find(&mut self) -> bool {
        self.start(|window, cx| window.is_action_available(&Find, cx))
    }

    fn has_focus(&mut self, label: &str) -> bool {
        self.start(|window, _| {
            let element = window.try_find_by_label(label);
            element.is_some_and(|element| element.focused() == Some(true))
        })
    }
}

#[gpui_kit::test]
fn the_command_moves_the_focus_to_the_filter_of_a_table(cx: &mut TestAppContext) {
    let mut desk = Desk::with(kogu::tools(), Values::default(), cx);
    assert!(!desk.enables_find(), "the start page has no result");
    // The tool shows the table of all codes for an empty field.
    desk.open("http-status");
    assert!(desk.enables_find());
    // The focus is in a field of the form.
    desk.press("cmd-f");
    assert!(desk.has_focus("Filter Status codes"));
}

#[gpui_kit::test]
fn the_command_opens_the_search_of_a_text(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("letters");
    assert!(!desk.enables_find(), "the tool has no result");
    desk.hides("Find…");
    desk.press("alt-cmd-e");
    assert!(desk.enables_find());
    desk.search("find…");
    assert!(desk.lists("Find…"));
    desk.press("enter");
    assert!(desk.start(|window, cx| window.focused_input(cx).is_some()));

    desk.open("dice");
    desk.press("cmd-enter");
    assert!(!desk.enables_find(), "the result has only facts");
}
