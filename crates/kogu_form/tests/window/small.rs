//! The fields with one line.

use gpui_kit::{ClipboardItem, component::input::AnyInputState};

use super::*;

fn fields(_: &Input) -> Vec<Field> {
    vec![
        Field::line("zone", "Time zone").suggest(&["Asia/Tokyo", "Asia/Seoul", "Europe/Paris"]),
        Field::line("url", "URL").hint("https://example.com"),
        Field::secret("key", "Key"),
    ]
}

#[gpui_kit::test]
fn return_submits_a_line(cx: &mut TestAppContext) {
    let mut desk = Desk::new(fields, cx);
    desk.focus("url");
    desk.write("a.example");
    desk.press("left left");
    desk.write("-");
    assert_eq!(desk.text("url"), "a.examp-le");
    assert_eq!(desk.editor().1, 8..8);
    assert_eq!(desk.events(), [FormEvent::Changed; 2]);
    desk.press("enter");
    assert_eq!(desk.events(), [FormEvent::Submit]);
    desk.press("cmd-enter");
    assert_eq!(desk.events(), [FormEvent::Submit]);
    desk.focus("key");
    desk.press("enter");
    assert_eq!(desk.events(), [FormEvent::Submit]);
}

#[gpui_kit::test]
fn the_keyboard_selects_a_suggestion(cx: &mut TestAppContext) {
    let mut desk = Desk::new(fields, cx);
    desk.focus("zone");
    desk.write("asia");
    desk.press("down down enter");
    assert_eq!(desk.text("zone"), "Asia/Seoul");
    assert!(!desk.events().contains(&FormEvent::Submit));
    desk.press("enter");
    assert_eq!(desk.events(), [FormEvent::Submit]);
    desk.press("cmd-z");
    assert_eq!(desk.text("zone"), "asia");

    // The arrow opens the list of an empty field.
    desk.press("cmd-a backspace down down down enter");
    assert_eq!(desk.text("zone"), "Europe/Paris");
}

#[gpui_kit::test]
fn a_line_accepts_other_texts(cx: &mut TestAppContext) {
    let mut desk = Desk::new(fields, cx);
    desk.focus("zone");
    desk.write("Asia/T");
    desk.events();
    desk.press("enter");
    assert_eq!(desk.text("zone"), "Asia/T");
    assert_eq!(desk.events(), [FormEvent::Submit]);
}

#[gpui_kit::test]
fn a_line_has_no_line_breaks(cx: &mut TestAppContext) {
    let mut desk = Desk::with_input(fields, Input::default().with("url", "a\nb"), cx);
    assert_eq!(desk.text("url"), "ab");
    desk.show(Input::default().with("url", "c\nd"));
    assert_eq!(desk.text("url"), "cd");
    assert_eq!(desk.events(), [], "the page set the values");
}

#[gpui_kit::test]
fn nobody_copies_a_secret(cx: &mut TestAppContext) {
    let mut desk = Desk::with_input(fields, Input::default().with("key", "hidden words"), cx);
    let mark = ClipboardItem::new_string("before".to_owned());
    desk.cx.write_to_clipboard(mark);
    let is_masked = |desk: &mut Desk<'_>| {
        desk.act(|window, cx| match window.focused_input(cx) {
            Some(AnyInputState::Input(state)) => state.read(cx).presentation().is_masked(),
            _ => panic!("a line has the focus"),
        })
    };
    desk.focus("key");
    assert!(is_masked(&mut desk));
    desk.press("cmd-a cmd-c cmd-x");
    assert_eq!(desk.clipboard().as_deref(), Some("before"));
    assert_eq!(desk.text("key"), "hidden words");

    desk.click("key-show");
    desk.focus("key");
    assert!(!is_masked(&mut desk));
    desk.press("cmd-a cmd-c cmd-x");
    assert_eq!(desk.clipboard().as_deref(), Some("before"));
    assert_eq!(desk.text("key"), "hidden words");
    desk.press("cmd-v");
    assert_eq!(desk.text("key"), "before");

    desk.click("key-show");
    desk.focus("key");
    assert!(is_masked(&mut desk));
}
