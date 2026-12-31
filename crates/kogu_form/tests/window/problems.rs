//! The problems below the fields.

use gpui_kit::{Entity, component::input::AnyInputState};
use kogu_tool::{Language, Problem};

use super::*;

fn fields(input: &Input) -> Vec<Field> {
    let mut fields = vec![Field::text("pattern", "Pattern", Language::Json)];
    if input.mode() != "short" {
        fields.push(Field::text("text", "Text", Language::Plain));
    }
    fields
}

fn show(desk: &mut Desk<'_>, problem: Option<Problem>) {
    desk.form(|form, window, cx| form.show_problem(problem.as_ref(), window, cx));
}

/// Returns the number of underlined parts in the editor with the focus.
fn underlines(desk: &mut Desk<'_>) -> usize {
    desk.act(|window, cx| {
        let editor: Entity<_> = match window.focused_input(cx) {
            Some(AnyInputState::Editor(state)) => state.clone(),
            _ => panic!("an editor has the focus"),
        };
        editor.read(cx).diagnostics().map_or(0, |all| all.len())
    })
}

#[gpui_kit::test]
fn a_problem_leads_to_its_place(cx: &mut TestAppContext) {
    let input = Input::default().with("pattern", "[1,\n2,,3]");
    let mut desk = Desk::with_input(fields, input, cx);
    let problem = Problem::new("A value is missing.")
        .in_field("pattern")
        .at(6..7);
    show(&mut desk, Some(problem));
    assert!(desk.has("pattern-problem"));
    assert!(!desk.has("text-problem"));

    desk.click("pattern-place");
    assert_eq!(desk.editor(), ("[1,\n2,,3]".to_owned(), 6..7));
    assert_eq!(underlines(&mut desk), 1);

    show(&mut desk, None);
    assert!(!desk.has("pattern-problem"));
    assert_eq!(underlines(&mut desk), 0);
}

#[gpui_kit::test]
fn a_change_removes_the_underline_at_once(cx: &mut TestAppContext) {
    let mut desk = Desk::with_input(fields, Input::default().with("pattern", "(a"), cx);
    let problem = Problem::new("A bracket is open.")
        .in_field("pattern")
        .at(0..1);
    show(&mut desk, Some(problem.clone()));
    desk.focus("text");
    desk.write("x");
    assert!(desk.has("pattern-place"), "another field changed");

    desk.focus("pattern");
    desk.write("b");
    assert_eq!(underlines(&mut desk), 0);
    assert!(!desk.has("pattern-place"));
    assert!(
        desk.has("pattern-problem"),
        "the message waits for the next result"
    );

    show(&mut desk, Some(problem));
    desk.show(Input::default().with("pattern", "()"));
    assert_eq!(underlines(&mut desk), 0);
    assert!(!desk.has("pattern-place"));
}

#[gpui_kit::test]
fn the_form_shows_only_the_problems_of_its_fields(cx: &mut TestAppContext) {
    let mut desk = Desk::new(fields, cx);
    let general = Problem::new("The network is away.");
    let of_text = Problem::new("The text is empty.").in_field("text");
    assert!(!desk.form(|form, _, _| form.shows(&general)));
    assert!(desk.form(|form, _, _| form.shows(&of_text)));

    // A place outside the text and a place at its end are no error.
    show(&mut desk, Some(of_text.clone().at(4..9)));
    assert!(desk.has("text-place"));
    show(&mut desk, Some(Problem::canceled()));
    assert!(!desk.has("text-problem"));

    desk.show(Input::new("short"));
    assert!(!desk.form(|form, _, _| form.shows(&of_text)));
    show(&mut desk, Some(of_text));
    assert!(!desk.has("text-problem"));
}
