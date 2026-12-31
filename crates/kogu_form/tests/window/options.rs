//! The choices, the switches, and the numbers.

use gpui_kit::px;
use kogu_tool::{Choice, Language, Problem};

use super::*;

const SIZES: &[Choice] = &[
    Choice::new("small", "Small"),
    Choice::new("medium", "Medium"),
    Choice::new("large", "Large"),
];
const HASHES: &[Choice] = &[
    Choice::new("md5", "MD5"),
    Choice::new("sha1", "SHA-1"),
    Choice::new("sha224", "SHA-224"),
    Choice::new("sha256", "SHA-256"),
    Choice::new("sha384", "SHA-384"),
    Choice::new("sha512", "SHA-512"),
    Choice::new("sha3", "SHA3-256"),
    Choice::new("blake3", "BLAKE3"),
];

fn fields(_: &Input) -> Vec<Field> {
    vec![
        Field::choice("size", "Size", SIZES).preselect("medium"),
        Field::choice("hash", "Algorithm", HASHES).help("The type of the checksum"),
        Field::switch("sorted", "Sort keys", false),
        Field::number("indent", "Indentation", 2, -5, 10),
        Field::text("data", "Data", Language::Plain),
    ]
}

#[gpui_kit::test]
fn the_arrow_keys_select_a_value(cx: &mut TestAppContext) {
    let mut desk = Desk::new(fields, cx);
    assert_eq!(desk.input().choice("size"), "medium");
    desk.focus("size");
    desk.press("right");
    assert_eq!(desk.input().choice("size"), "large");
    desk.press("left left");
    assert_eq!(desk.input().choice("size"), "small");
    assert_eq!(desk.events(), [FormEvent::Changed; 3]);
    desk.press("cmd-enter");
    assert_eq!(desk.events(), [FormEvent::Submit]);
    desk.click("size-large");
    assert_eq!(desk.input().choice("size"), "large");
}

#[gpui_kit::test]
fn a_short_choice_has_its_name_and_its_state(cx: &mut TestAppContext) {
    let mut desk = Desk::new(fields, cx);
    let (name, states) = desk.act(|window, _| {
        let state = |id: &'static str| window.find(id).selected();
        let states = ["size-small", "size-medium", "size-large"].map(state);
        let name = window.find("size-choice").label().map(str::to_owned);
        (name, states)
    });
    assert_eq!(name.as_deref(), Some("Size"));
    assert_eq!(states, [Some(false), Some(true), Some(false)]);

    // Tab goes past the row in one step, and comes back to the selected value.
    desk.focus("size");
    desk.press("tab shift-tab right");
    assert_eq!(desk.input().choice("size"), "large");
}

#[gpui_kit::test]
fn a_long_choice_has_a_list_with_a_search(cx: &mut TestAppContext) {
    let mut desk = Desk::new(fields, cx);
    desk.focus("hash");
    desk.press("enter");
    desk.write("blake");
    desk.press("down enter");
    assert_eq!(desk.input().choice("hash"), "blake3");
    assert_eq!(desk.events(), [FormEvent::Changed]);

    desk.show(Input::default().with_choice("hash", "sha256"));
    desk.focus("hash");
    desk.press("enter down enter");
    assert_eq!(desk.input().choice("hash"), "sha384");
}

#[gpui_kit::test]
fn the_space_bar_turns_a_switch(cx: &mut TestAppContext) {
    let mut desk = Desk::new(fields, cx);
    desk.focus("sorted");
    desk.press("space");
    assert!(desk.input().is_on("sorted"));
    desk.click("sorted");
    assert!(!desk.input().is_on("sorted"));
    assert_eq!(desk.events(), [FormEvent::Changed; 2]);
}

#[gpui_kit::test]
fn a_number_stays_in_its_range(cx: &mut TestAppContext) {
    let mut desk = Desk::new(fields, cx);
    desk.focus("indent");
    desk.press("up");
    assert_eq!(desk.input().number("indent"), 3);
    desk.press("cmd-a backspace");
    assert_eq!(desk.editor().0, "", "the user can remove the number");
    assert_eq!(desk.input().number("indent"), 3);
    desk.write("-");
    assert_eq!(desk.editor().0, "-");
    desk.write("4");
    assert_eq!(desk.input().number("indent"), -4);
    desk.write("x.");
    assert_eq!(desk.editor().0, "-4", "the field takes only digits");
    desk.write("2");
    assert_eq!(desk.editor().0, "-42");
    assert_eq!(desk.input().number("indent"), -5);

    // The field shows the used number after the focus leaves it.
    desk.focus("data");
    desk.focus("indent");
    assert_eq!(desk.editor().0, "-5");
    desk.press("cmd-a backspace");
    desk.events();
    desk.press("enter");
    assert_eq!(desk.editor().0, "-5");
    assert_eq!(desk.events(), [FormEvent::Submit]);
}

#[gpui_kit::test]
fn the_page_sets_the_options(cx: &mut TestAppContext) {
    let mut desk = Desk::new(fields, cx);
    let input = Input::default()
        .with_choice("size", "large")
        .with("indent", Value::Number(7));
    desk.show(input);
    desk.focus("indent");
    assert_eq!(desk.editor().0, "7");
    assert_eq!(desk.input().choice("size"), "large");
    assert_eq!(desk.events(), []);
}

#[gpui_kit::test]
fn a_tool_without_options_has_no_row(cx: &mut TestAppContext) {
    fn no_options(_: &Input) -> Vec<Field> {
        vec![Field::text("data", "Data", Language::Plain)]
    }
    let mut desk = Desk::new(no_options, cx);
    let top = desk.act(|window, _| window.find("data-field").bounds().top());
    assert!(top < px(16.), "only the margin of the inputs is above");
}

#[gpui_kit::test]
fn a_problem_of_an_option_is_below_the_row(cx: &mut TestAppContext) {
    let mut desk = Desk::new(fields, cx);
    let problem = Problem::new("The indentation is too large.").in_field("indent");
    desk.form(|form, window, cx| form.show_problem(Some(&problem), window, cx));
    assert!(desk.has("indent-problem"));
}
