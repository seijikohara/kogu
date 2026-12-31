//! The editors for long texts, and the file in the place of a text.

use std::{
    fs,
    time::{Duration, Instant},
};

use gpui_kit::{
    App, AppContext as _, ClipboardItem, Entity, EntityInputHandler as _, TestAppContext, Window,
    component::{WindowExt as _, input::EditorState},
    px,
    test::TestWindowExt as _,
};
use kogu_form::{Arrangement, FormEvent};
use kogu_tool::{Choice, Field, Input, Language, Value};
use kogu_ui::long_lines::SEARCH_LINE_LIMIT;

use super::Desk;

const FORMS: &[Choice] = &[
    Choice::new("plain", "Plain"),
    Choice::new("key", "With a key"),
];

/// A tool whose choice adds a field.
fn fields(input: &Input) -> Vec<Field> {
    let mut fields = vec![
        Field::choice("form", "Form", FORMS),
        Field::content("data", "Data", Language::Json).hint("Paste JSON"),
    ];
    if input.choice("form") == "key" {
        fields.push(Field::text("key", "Key", Language::Plain));
    }
    fields
}

fn two_texts(_: &Input) -> Vec<Field> {
    vec![
        Field::text("left", "Left", Language::Plain),
        Field::text("right", "Right", Language::Plain),
    ]
}

fn editor(window: &mut Window, cx: &mut App) -> Entity<EditorState> {
    let input = window.focused_input(cx).expect("an editor has the focus");
    input.as_editor().expect("the text is long").clone()
}

#[gpui_kit::test]
fn typing_reaches_the_input_and_keeps_the_caret(cx: &mut TestAppContext) {
    let mut desk = Desk::new(fields, cx);
    desk.form(|form, window, cx| form.focus_first(window, cx));
    desk.write("1234");
    assert_eq!(desk.text("data"), "1234");
    let events = desk.events();
    assert!(!events.is_empty());
    assert!(events.iter().all(|event| *event == FormEvent::Changed));

    desk.press("left left");
    desk.write("0");
    desk.write("5");
    // The page showed the fields after both changes.
    assert_eq!(desk.editor(), ("120534".to_owned(), 4..4));
    assert_eq!(desk.text("data"), "120534");
}

#[gpui_kit::test]
fn an_unfinished_composition_stays(cx: &mut TestAppContext) {
    let mut desk = Desk::with_input(fields, Input::default().with("data", "a"), cx);
    desk.focus("data");
    desk.press("cmd-down");
    desk.act(|window, cx| {
        editor(window, cx).update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "にほ", Some(2..2), window, cx);
        });
    });
    // Another change makes the page show the fields again.
    let input = desk.input().with_choice("form", "key");
    desk.show(input);
    desk.act(|window, cx| {
        let editor = editor(window, cx);
        assert!(editor.read(cx).is_composing());
        assert_eq!(editor.read(cx).value(), "aにほ");
    });
}

#[gpui_kit::test]
fn one_undo_restores_a_replaced_text(cx: &mut TestAppContext) {
    let mut desk = Desk::new(fields, cx);
    desk.focus("data");
    desk.write("mine");
    desk.events();
    desk.show(Input::default().with("data", "example"));
    assert_eq!(desk.editor().0, "example");
    assert_eq!(desk.events(), [], "`show` sends no event");

    desk.press("cmd-z");
    assert_eq!(desk.editor().0, "mine");
    assert_eq!(desk.text("data"), "mine");
    assert_eq!(desk.events(), [FormEvent::Changed]);
}

#[gpui_kit::test]
fn a_value_stays_after_its_field_disappears(cx: &mut TestAppContext) {
    let start = Input::default().with_choice("form", "key").with("key", "k");
    let mut desk = Desk::with_input(fields, start, cx);
    desk.focus("key");
    desk.write("1");
    let key = desk.text("key");
    let input = desk.input().with_choice("form", "plain");
    desk.show(input);
    assert!(!desk.has("key-field"));
    assert_eq!(desk.text("key"), key);
    let input = desk.input().with_choice("form", "key");
    desk.show(input);
    desk.focus("key");
    assert_eq!(desk.editor().0, key);
}

#[gpui_kit::test]
fn command_return_submits_and_return_adds_a_line(cx: &mut TestAppContext) {
    let mut desk = Desk::new(fields, cx);
    desk.focus("data");
    desk.press("enter");
    assert_eq!(desk.text("data"), "\n");
    assert_eq!(desk.events(), [FormEvent::Changed]);
    desk.press("cmd-enter");
    assert_eq!(desk.text("data"), "\n");
    assert_eq!(desk.events(), [FormEvent::Submit]);
}

#[gpui_kit::test]
fn tab_leaves_an_editor(cx: &mut TestAppContext) {
    let mut desk = Desk::with_input(two_texts, Input::default().with("right", "r"), cx);
    desk.focus("left");
    for _ in 0..4 {
        desk.press("tab");
        let is_right = desk.act(|window, cx| {
            window
                .focused_input(cx)
                .is_some_and(|input| input.value(cx) == "r")
        });
        if is_right {
            assert_eq!(desk.text("left"), "");
            return;
        }
    }
    panic!("the focus does not reach the second editor");
}

#[gpui_kit::test]
fn the_buttons_paste_and_clear(cx: &mut TestAppContext) {
    let mut desk = Desk::with_input(fields, Input::default().with("data", "old"), cx);
    desk.cx
        .write_to_clipboard(ClipboardItem::new_string("[1]\n[2]".to_owned()));
    desk.click("data-paste");
    assert_eq!(desk.text("data"), "[1]\n[2]");
    let label = |desk: &mut Desk<'_>| {
        desk.act(|window, _| window.find("data-info").label().map(str::to_owned))
    };
    assert_eq!(label(&mut desk).as_deref(), Some("7 characters, 2 lines"));
    desk.press("cmd-a");
    assert_eq!(label(&mut desk).as_deref(), Some("7 characters selected"));

    desk.click("data-clear");
    assert_eq!(desk.text("data"), "");
    desk.press("cmd-z");
    assert_eq!(desk.text("data"), "[1]\n[2]");
}

#[gpui_kit::test]
fn a_dropped_file_replaces_the_text_of_a_content(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("data.json");
    fs::write(&file, "[true]").unwrap();
    let mut desk = Desk::with_input(fields, Input::default().with("data", "mine"), cx);
    desk.drop_on("data-field", std::slice::from_ref(&file));
    assert_eq!(desk.value("data"), Some(Value::Paths(vec![file.clone()])));
    assert!(desk.has("data-file"));

    // The text returns without the file.
    desk.click("data-remove");
    assert_eq!(desk.text("data"), "mine");
    assert!(!desk.has("data-file"));

    // The file receives the focus, so the keyboard also removes it.
    desk.drop_on("data-field", std::slice::from_ref(&file));
    desk.events();
    desk.press("cmd-enter backspace");
    assert_eq!(desk.text("data"), "mine");
    assert_eq!(desk.events(), [FormEvent::Submit, FormEvent::Changed]);
    desk.write("!");
    assert!(
        desk.text("data").contains('!'),
        "the editor has the focus again"
    );
    desk.press("cmd-z");

    desk.events();
    desk.drop_on("data-field", &[folder.path().to_owned()]);
    assert_eq!(desk.text("data"), "mine");
    assert_eq!(desk.notices(), 1, "the form explains the refusal");
    assert_eq!(desk.events(), []);
}

#[gpui_kit::test]
fn a_panel_selects_the_file_of_a_content(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("data.json");
    fs::write(&file, "[true]").unwrap();
    let mut desk = Desk::new(fields, cx);
    desk.click("data-open");
    let chosen = file.clone();
    desk.cx.simulate_path_prompt_response(|options| {
        assert!(options.files && !options.directories && !options.multiple);
        Some(vec![chosen])
    });
    desk.act(|_, _| {});
    assert_eq!(desk.value("data"), Some(Value::Paths(vec![file])));
}

#[gpui_kit::test]
fn a_dropped_file_becomes_the_text(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("notes.txt");
    fs::write(&file, "one\ntwo").unwrap();
    let mut desk = Desk::with_input(two_texts, Input::default().with("left", "mine"), cx);
    desk.arrange(Arrangement::Row);
    desk.drop_on("left-field", std::slice::from_ref(&file));
    assert_eq!(desk.text("left"), "one\ntwo");
    assert_eq!(desk.text("right"), "");
    desk.focus("left");
    desk.press("cmd-z");
    assert_eq!(desk.text("left"), "mine");

    let bytes = folder.path().join("image");
    fs::write(&bytes, [0xFF, 0xD8, 0xFF]).unwrap();
    desk.drop_on("right-field", &[bytes]);
    assert_eq!(desk.text("right"), "");
    assert_eq!(desk.notices(), 1, "the form explains the refusal");

    // The field takes no file above the limit.
    let large = folder.path().join("large.txt");
    fs::write(&large, "a".repeat(10_000_001)).unwrap();
    desk.drop_on("right-field", &[large]);
    assert_eq!(desk.text("right"), "");
}

#[gpui_kit::test]
fn a_long_text_has_no_colors(cx: &mut TestAppContext) {
    let mut desk = Desk::with_input(fields, Input::default().with("data", "[1]"), cx);
    desk.focus("data");
    let language =
        |desk: &mut Desk<'_>| desk.act(|window, cx| editor(window, cx).read(cx).language_name());
    assert_eq!(language(&mut desk), "json");
    let long = "1234567\n".repeat(150_000);
    desk.cx.write_to_clipboard(ClipboardItem::new_string(long));
    desk.press("cmd-a cmd-v");
    assert_eq!(desk.text("data").len(), 1_200_000);
    assert_eq!(language(&mut desk), "text");
    desk.press("cmd-z");
    assert_eq!(language(&mut desk), "json");
}

/// Returns whether the search of the editor is open.
fn is_searching(desk: &mut Desk<'_>, id: &str) -> bool {
    desk.focus(id);
    desk.act(|window, cx| editor(window, cx).read(cx).search_session().open)
}

fn paste(desk: &mut Desk<'_>, text: String) {
    desk.cx.write_to_clipboard(ClipboardItem::new_string(text));
    desk.press("cmd-a cmd-v");
}

#[gpui_kit::test]
fn a_text_with_a_long_line_has_no_search(cx: &mut TestAppContext) {
    let long = "a\"".repeat(SEARCH_LINE_LIMIT);
    let mut desk = Desk::with_input(fields, Input::default().with("data", &*long), cx);
    desk.focus("data");
    desk.press("cmd-f");
    assert_eq!(desk.notices(), 1, "the form explains the reason");
    assert!(!is_searching(&mut desk, "data"));

    // The search returns with short lines, also after a change by the page.
    paste(&mut desk, "[1]".to_owned());
    desk.press("cmd-f");
    assert_eq!(desk.notices(), 0);
    assert!(is_searching(&mut desk, "data"));
    desk.show(Input::default().with("data", &*long));
    assert!(!is_searching(&mut desk, "data"), "the open search closes");
    desk.show(Input::default().with("data", "[1]"));
    desk.focus("data");
    desk.press("cmd-f");
    assert!(is_searching(&mut desk, "data"));
}

#[gpui_kit::test]
fn typing_in_a_line_changes_the_search(cx: &mut TestAppContext) {
    let line = "a".repeat(SEARCH_LINE_LIMIT);
    let mut desk = Desk::with_input(fields, Input::default().with("data", line), cx);
    desk.focus("data");
    desk.write("b");
    desk.press("cmd-f");
    assert_eq!(desk.notices(), 1);
    desk.press("backspace cmd-f");
    assert_eq!(desk.notices(), 0);
    assert!(is_searching(&mut desk, "data"));
}

#[gpui_kit::test]
fn typing_in_a_huge_text_is_fast(cx: &mut TestAppContext) {
    /// The limit for the change, the check of the lines, and the update of the page. A key needs
    /// 30 ms on an M2 Pro, and a runner of GitHub is up to three times slower.
    const FAST: Duration = Duration::from_millis(200);
    let line = "a line with a normal length for a text\n";
    let text = line.repeat(10_000_000 / line.len());
    let mut desk = Desk::with_input(fields, Input::default().with("data", text), cx);
    desk.focus("data");
    let window = desk.window;
    // Other tests can use the processor at the same time.
    let times = (0..5).map(|_| {
        let start = Instant::now();
        let typing = |_, window: &mut Window, cx: &mut App| window.input("x", cx);
        desk.cx.update_window(window, typing).unwrap();
        desk.cx.run_until_parked();
        start.elapsed()
    });
    let time = times.min().unwrap();
    println!("A key needed {time:?}");
    assert!(time < FAST, "{time:?}");
    assert!(desk.text("data").starts_with("xxxxxa line"));
}

#[gpui_kit::test]
fn the_large_fields_share_the_height(cx: &mut TestAppContext) {
    let mut desk = Desk::new(two_texts, cx);
    let bounds = |desk: &mut Desk<'_>| {
        desk.act(|window, _| {
            let bounds = |id| window.find(id).bounds();
            (bounds("left-field"), bounds("right-field"))
        })
    };
    let (left, right) = bounds(&mut desk);
    assert_eq!(left.size, right.size);
    assert!(left.bottom() <= right.top());
    let editor = desk.act(|window, _| window.find("left-editor").bounds());
    assert_eq!(left.bottom(), editor.bottom(), "the editor fills the field");

    desk.arrange(Arrangement::Row);
    let (left, right) = bounds(&mut desk);
    assert_eq!(left.size, right.size);
    assert_eq!(left.top(), right.top());
    assert!(left.right() <= right.left());
}

/// Has a short field between two large ones.
fn mixed(_: &Input) -> Vec<Field> {
    vec![
        Field::text("left", "Left", Language::Plain),
        Field::line("name", "Name"),
        Field::text("right", "Right", Language::Plain),
    ]
}

#[gpui_kit::test]
fn a_column_uses_the_height_of_the_page(cx: &mut TestAppContext) {
    // The page has a margin below the last field.
    const MARGIN: f32 = 12.;
    for (fields, last) in [
        (fields as super::Fields, "data"),
        (two_texts, "right"),
        (mixed, "right"),
    ] {
        let mut desk = Desk::new(fields, cx);
        desk.act(|window, _| {
            let field = window.find(format!("{last}-field")).bounds();
            let editor = window.find(format!("{last}-editor")).bounds();
            let result = window.find("result").bounds();
            assert_eq!(field.bottom(), result.top() - px(MARGIN));
            assert_eq!(field.bottom(), editor.bottom());
        });
    }
    let mut desk = Desk::new(mixed, cx);
    desk.act(|window, _| {
        let of = |id| window.find(id).bounds();
        assert!(of("left-field").bottom() < of("name-field").top());
        assert!(of("name-field").bottom() < of("right-field").top());
        assert_eq!(of("left-field").size, of("right-field").size);
    });
}

#[gpui_kit::test]
fn the_first_title_is_level_with_the_title_of_a_result(cx: &mut TestAppContext) {
    // A result has a title bar of 40 points, and the title of a field has 24 points.
    let expected = px((40. - 24.) / 2.);
    let mut desk = Desk::new(two_texts, cx);
    let top = desk.act(|window, _| window.find("left-field").bounds().top());
    assert_eq!(top, expected);
}
