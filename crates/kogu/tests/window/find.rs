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
fn the_command_leaves_the_text_of_a_form_for_the_result(cx: &mut TestAppContext) {
    let mut desk = Desk::with(kogu::tools(), Values::default(), cx);
    desk.open("table");
    let source = desk.act(|window, cx| window.focused_input(cx));
    let source = source.unwrap().as_editor().unwrap().clone();
    let is_searching = |desk: &mut Desk<'_>| {
        let source = source.clone();
        desk.cx.update(|cx| source.read(cx).search_session().open)
    };
    desk.press("alt-cmd-e");
    desk.press("cmd-f");
    assert!(desk.has_focus("Filter Rows"));
    assert!(!is_searching(&mut desk));
    desk.press("shift-cmd-backspace");
    // Without a result, the search opens in the form.
    assert!(!desk.enables_find());
    desk.press("cmd-f");
    assert!(is_searching(&mut desk));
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
