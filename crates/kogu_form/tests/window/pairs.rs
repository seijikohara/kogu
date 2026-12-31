//! The rows with names and values.

use gpui_kit::px;
use kogu_tool::Pair;

use super::*;

fn fields(_: &Input) -> Vec<Field> {
    vec![Field::pairs(
        "headers",
        "Headers",
        &["Accept", "Authorization"],
        &["text/plain"],
    )]
}

fn rows(pairs: &[(&str, &str)]) -> Vec<Pair> {
    let row = |(name, value): &(&str, &str)| Pair::new(*name, *value);
    pairs.iter().map(row).collect()
}

fn with(pairs: &[(&str, &str)]) -> Input {
    let mut input = Input::default();
    input.set("headers", Value::Pairs(rows(pairs)));
    input
}

fn pairs(desk: &mut Desk<'_>) -> Vec<Pair> {
    match desk.value("headers") {
        Some(Value::Pairs(pairs)) => pairs,
        other => panic!("{other:?}"),
    }
}

#[gpui_kit::test]
fn typing_in_the_last_row_adds_an_empty_one(cx: &mut TestAppContext) {
    let mut desk = Desk::new(fields, cx);
    assert!(desk.has("headers-row-0"));
    assert!(!desk.has("headers-row-1"));
    desk.focus("headers");
    desk.write("Host");
    assert!(desk.has("headers-row-1"));
    assert!(!desk.has("headers-row-2"));
    assert_eq!(pairs(&mut desk), rows(&[("Host", "")]));

    // Return moves to the next cell, and the caret stays while the user types.
    desk.press("enter");
    desk.write("a.b");
    desk.press("left");
    desk.write("-");
    assert_eq!(desk.editor(), ("a.-b".to_owned(), 3..3));
    desk.press("enter");
    desk.write("X");
    assert_eq!(pairs(&mut desk), rows(&[("Host", "a.-b"), ("X", "")]));
    assert!(!desk.events().contains(&FormEvent::Submit));
    desk.press("cmd-enter");
    assert_eq!(desk.events(), [FormEvent::Submit]);
}

#[gpui_kit::test]
fn a_row_disappears_with_its_button(cx: &mut TestAppContext) {
    let mut desk = Desk::with_input(fields, with(&[("a", "1"), ("b", "2"), ("c", "3")]), cx);
    assert!(desk.has("headers-row-3"));
    assert!(!desk.has("headers-remove-3"), "the empty row stays");
    desk.click("headers-remove-1");
    assert_eq!(pairs(&mut desk), rows(&[("a", "1"), ("c", "3")]));
    assert_eq!(desk.editor().0, "c", "the next row has the focus");
    assert_eq!(desk.events(), [FormEvent::Changed]);
    desk.press("cmd-a backspace tab cmd-a backspace");
    assert_eq!(pairs(&mut desk), rows(&[("a", "1")]));
}

#[gpui_kit::test]
fn the_mark_turns_a_row_off(cx: &mut TestAppContext) {
    let mut desk = Desk::with_input(fields, with(&[("a", "1")]), cx);
    desk.click("headers-on-0");
    assert!(!pairs(&mut desk)[0].is_on);
    let mut input = with(&[("a", "1")]);
    desk.show(input.clone());
    assert!(pairs(&mut desk)[0].is_on);
    desk.click("headers-on-0");
    assert!(!pairs(&mut desk)[0].is_on, "the mark follows the page");

    input.set("headers", Value::Pairs(Vec::new()));
    desk.show(input);
    assert!(!desk.has("headers-row-1"));
}

#[gpui_kit::test]
fn the_rows_offer_names_and_values(cx: &mut TestAppContext) {
    let mut desk = Desk::new(fields, cx);
    desk.focus("headers");
    desk.write("auth");
    desk.press("down enter");
    assert_eq!(desk.editor().0, "Authorization");
    desk.press("enter");
    desk.write("plain");
    desk.press("down enter");
    let expected = rows(&[("Authorization", "text/plain")]);
    assert_eq!(pairs(&mut desk), expected);
}

#[gpui_kit::test]
fn the_rows_take_only_the_necessary_height(cx: &mut TestAppContext) {
    let mut desk = Desk::with_input(fields, with(&[("a", "1")]), cx);
    let (field, result) = desk.act(|window, _| {
        let bounds = |id| window.find(id).bounds();
        (bounds("headers-field"), bounds("result"))
    });
    assert!(field.size.height > px(60.), "two rows and the title");
    assert!(field.bottom() < result.top());
    assert!(result.top() - field.bottom() < px(20.));
}
