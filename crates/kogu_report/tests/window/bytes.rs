//! Bytes that the user selects and copies.

use std::sync::Arc;

use gpui_kit::{
    Modifiers, MouseButton, Pixels, Point, TestAppContext,
    base::test_support::texts,
    point,
    test::{TestEventExt as _, TestWindowExt as _},
};
use kogu_report::ReportEvent;
use kogu_tool::{Bytes, Clipping, Report};

use crate::Desk;

const BYTES: (&str, usize) = ("section", 0);
const HUGE: usize = 20_000_000;

fn bytes(content: &[u8]) -> Report {
    Report::new().with(Bytes {
        title: "Content".to_owned(),
        content: Arc::from(content),
        start: 0x100,
    })
}

/// Returns the middle of a character in a row. The first digit has the number 10.
fn place(desk: &mut Desk, row: usize, character: usize) -> Point<Pixels> {
    desk.act(|window, _| {
        let row = window.find(("bytes-row", row)).bounds();
        let texts = texts(window);
        let text = texts
            .iter()
            .find(|text| row.contains(&text.bounds().center()));
        let (text, bounds) = text.map(|text| (text.text(), text.bounds())).unwrap();
        let width = bounds.size.width / text.len() as f32;
        point(
            bounds.left() + width * (character as f32 + 0.5),
            row.center().y,
        )
    })
}

fn drag(desk: &mut Desk, from: Point<Pixels>, to: Point<Pixels>) {
    desk.act(|window, cx| {
        window.pointer_move(from, None, cx);
        window.pointer_down(from, MouseButton::Left, cx);
        window.pointer_move(to, Some(MouseButton::Left), cx);
        window.pointer_up(to, MouseButton::Left, cx);
    });
}

#[gpui_kit::test]
fn bytes_have_positions_numbers_and_characters(cx: &mut TestAppContext) {
    let mut desk = Desk::with(bytes(b"Hello, world!\n\0\xff!"), cx);
    let row = "00000100  48 65 6c 6c 6f 2c 20 77  6f 72 6c 64 21 0a 00 ff  Hello, world!...";
    assert!(desk.has_text(row));
    assert!(desk.has_text("00000110  21"));
    assert!(desk.has_text("17 bytes"));
}

#[gpui_kit::test]
fn the_user_selects_with_the_pointer(cx: &mut TestAppContext) {
    let mut desk = Desk::with(bytes(b"Hello, world!\n\0\xff!"), cx);
    let (first, last) = (place(&mut desk, 0, 10), place(&mut desk, 0, 23));
    drag(&mut desk, first, last);
    assert!(desk.has_text("5 bytes selected"));
    desk.press("cmd-c");
    assert_eq!(desk.clipboard().0, "48 65 6c 6c 6f");
    // A selection in the characters gives characters.
    let (first, last) = (place(&mut desk, 0, 67), place(&mut desk, 0, 71));
    drag(&mut desk, first, last);
    desk.press("cmd-c");
    assert_eq!(desk.clipboard().0, "world");
    // The shift key extends the selection.
    desk.act(|window, cx| window.change_modifiers(Modifiers::shift(), cx));
    let end = place(&mut desk, 1, 60);
    desk.click_at(end);
    desk.act(|window, cx| window.change_modifiers(Modifiers::none(), cx));
    assert!(desk.has_text("10 bytes selected"));
}

#[gpui_kit::test]
fn the_user_selects_with_the_keyboard(cx: &mut TestAppContext) {
    let mut desk = Desk::with(bytes(b"Hello, world!\n\0\xff!"), cx);
    let first = place(&mut desk, 0, 10);
    desk.click_at(first);
    assert!(desk.has_text("1 byte selected"));
    desk.press("right");
    desk.press("shift-right");
    desk.press("shift-right");
    assert!(desk.has_text("3 bytes selected"));
    desk.press("cmd-c");
    assert_eq!(desk.clipboard().0, "65 6c 6c");
    desk.press("shift-down");
    assert!(desk.has_text("16 bytes selected"));
    desk.press("cmd-a");
    assert!(desk.has_text("17 bytes selected"));
    desk.press("escape");
    assert!(!desk.has_text("selected"));
    desk.press("end");
    desk.press("cmd-c");
    assert_eq!(desk.clipboard().0, "21");
}

#[gpui_kit::test]
fn the_commands_use_the_selection_or_all_bytes(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let folder = tempfile::tempdir().unwrap();
    let mut desk = Desk::with(bytes(b"Hi\xff"), cx);
    desk.click(BYTES, "copy-hex");
    assert_eq!(desk.clipboard().0, "48 69 ff");
    desk.click(BYTES, "copy-text");
    assert_eq!(desk.clipboard().0, "Hi\u{fffd}");
    desk.click(BYTES, "save");
    let path = folder.path().join("bytes.bin");
    let target = path.clone();
    desk.cx.simulate_new_path_selection(|_| Some(target));
    desk.act(|_, _| {});
    assert_eq!(std::fs::read(path).unwrap(), b"Hi\xff");

    let second = place(&mut desk, 0, 13);
    desk.click_at(second);
    desk.click(BYTES, "copy-text");
    assert_eq!(desk.clipboard().0, "i");
    desk.click(BYTES, "use");
    assert_eq!(desk.events(), [ReportEvent::Use(Clipping::text("69"))]);
    // New bytes keep the selection if it is inside them.
    desk.show(bytes(b"Hello"));
    assert!(desk.has_text("1 byte selected"));
    desk.show(bytes(b"H"));
    assert!(!desk.has_text("selected"));
    desk.show(bytes(b""));
    assert!(desk.has_text("There are no bytes"));
}

#[gpui_kit::test]
fn huge_bytes_do_not_block_the_window(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.scroll_quickly(bytes(&vec![b'x'; HUGE]), "bytes");
    assert!(!desk.has_text("00000100 "));
    let place = desk.act(|window, _| window.find("bytes").bounds().center());
    desk.click_at(place);
    desk.press("end");
    assert!(desk.has_text("01312df0 "));
}
