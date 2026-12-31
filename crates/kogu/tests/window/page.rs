//! The page of a tool.

use kogu::{runner::MAX_UNFINISHED, work::Held};
use kogu_tool::{Clipping, Progress};

use super::*;

#[gpui_kit::test]
fn a_live_tool_runs_after_a_change(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("letters");
    assert_eq!(desk.outcome(), Outcome::Nothing);
    assert!(desk.has("try-example"));
    assert!(!desk.has("run"), "a live tool needs no button");
    desk.fill("source", "ruler");
    assert_eq!(desk.text().as_deref(), Some("RULER"));
    assert!(matches!(desk.outcome(), Outcome::Report(_)));

    // An empty required field is no failure.
    desk.fill("source", "");
    assert_eq!(desk.outcome(), Outcome::Nothing);
    assert_eq!(desk.text(), None);
}

#[gpui_kit::test]
fn a_problem_replaces_the_result(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("letters");
    desk.fill("source", "ruler");
    desk.fill("source", "one\nstop!");
    let Outcome::Problem(problem) = desk.outcome() else {
        panic!("the tool has a problem");
    };
    assert_eq!(problem.message, "The text has an exclamation mark.");
    assert_eq!(desk.text(), None);
    assert!(desk.has("problem"));

    desk.fill("source", "panic");
    let Outcome::Problem(problem) = desk.outcome() else {
        panic!("a panic is a problem");
    };
    assert!(problem.message.contains("error in Kogu"));
    desk.fill("source", "ruler");
    assert_eq!(
        desk.text().as_deref(),
        Some("RULER"),
        "the tool still works"
    );
}

#[gpui_kit::test]
fn a_problem_is_at_its_field_only_with_a_place(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("letters");
    desk.fill("source", "stop!");
    assert!(desk.has("problem"));
    assert!(desk.has("source-problem") && desk.has("source-place"));
    desk.fill("source", "stop?");
    assert!(desk.has("problem"));
    assert!(!desk.has("source-problem"), "the result has the message");
}

#[gpui_kit::test]
fn the_modes_keep_only_the_values_of_the_user(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("letters");
    desk.fill("source", "Ruler");
    assert_eq!(desk.input().choice("style"), "all");
    desk.press("ctrl-tab");
    assert_eq!(desk.input().mode(), "lower");
    assert_eq!(
        desk.input().choice("style"),
        "detect",
        "the default of the mode"
    );
    assert_eq!(desk.text().as_deref(), Some("ruler"));

    desk.fill("style", Value::Choice("all"));
    desk.press("ctrl-shift-tab");
    desk.press("ctrl-tab");
    assert_eq!(
        desk.input().choice("style"),
        "all",
        "the user selected the value"
    );
    assert_eq!(desk.input().text("source"), "Ruler");
}

#[gpui_kit::test]
fn the_keys_work_after_the_field_with_the_focus_disappeared(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("letters");
    let page = desk.page();
    desk.act(|window, cx| {
        let form = page.read(cx).form().clone();
        form.update(cx, |form, cx| form.go_to("style", None, window, cx));
    });
    // The other mode has other styles, so the form replaces the field.
    desk.press("ctrl-tab");
    desk.press("alt-cmd-e");
    assert!(desk.text().unwrap().starts_with("the folding ruler"));
}

#[gpui_kit::test]
fn a_click_selects_a_mode(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("letters");
    desk.act(|window, cx| window.within("modes").click(1_usize, cx));
    assert_eq!(desk.input().mode(), "lower");
}

#[gpui_kit::test]
fn the_example_and_the_clear_command_replace_the_values(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("letters");
    desk.click("try-example");
    assert!(desk.text().unwrap().starts_with("THE FOLDING RULER"));
    desk.click("clear");
    assert_eq!(desk.input().text("source"), "");
    assert_eq!(desk.outcome(), Outcome::Nothing);
    desk.press("alt-cmd-e");
    assert!(desk.text().is_some());
    desk.press("shift-cmd-backspace");
    assert_eq!(desk.text(), None);
}

#[gpui_kit::test]
fn a_page_keeps_its_values_and_its_result(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("letters");
    desk.fill("source", "ruler");
    desk.open("dice");
    assert_eq!(desk.fact("Throw").as_deref(), Some("1"));
    desk.press("cmd-n");
    assert_eq!(desk.tool(), None);
    desk.open("letters");
    assert_eq!(desk.input().text("source"), "ruler");
    assert_eq!(desk.text().as_deref(), Some("RULER"));
    desk.open("dice");
    assert_eq!(
        desk.fact("Throw").as_deref(),
        Some("1"),
        "the tool did not run"
    );
}

#[gpui_kit::test]
fn a_result_arrives_while_another_page_is_visible(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("letters");
    desk.change("source", "ruler");
    desk.open("dice");
    desk.open("letters");
    assert_eq!(desk.text().as_deref(), Some("RULER"));
}

#[gpui_kit::test]
fn a_click_and_a_change_repeat_a_random_tool(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("dice");
    desk.click("run");
    assert_eq!(desk.fact("Throw").as_deref(), Some("2"));
    desk.press("cmd-enter");
    assert_eq!(desk.fact("Throw").as_deref(), Some("3"));
    desk.fill("count", 5);
    assert_eq!(desk.fact("Throw").as_deref(), Some("4"));
    assert_eq!(desk.fact("Dice").as_deref(), Some("5"));
}

#[gpui_kit::test]
fn a_request_runs_only_after_a_click(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("lookup");
    desk.click("run");
    assert_eq!(desk.outcome(), Outcome::Nothing, "the name is missing");
    desk.press("alt-cmd-e");
    assert_eq!(
        desk.outcome(),
        Outcome::Nothing,
        "an example sends no request"
    );
    desk.click("run");
    assert_eq!(desk.fact("Name").as_deref(), Some("example.com"));
    desk.fill("name", "example.org");
    assert_eq!(desk.fact("Name").as_deref(), Some("example.com"));
    desk.press("cmd-enter");
    assert_eq!(desk.fact("Name").as_deref(), Some("example.org"));
}

#[gpui_kit::test]
fn a_slow_tool_shows_its_progress_and_stops(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("letters");
    desk.fill("source", "ruler");
    let held = desk.cx.update(Held::install);
    desk.change("source", "slow");
    desk.wait(Duration::from_millis(200));
    assert!(!desk.has("stop") && !desk.has("progress"));
    desk.wait(Duration::from_millis(400));
    assert!(desk.has("stop") && desk.has("progress"));
    assert_eq!(
        desk.text().as_deref(),
        Some("RULER"),
        "the earlier result stays"
    );
    let page = desk.page();
    desk.start(|_, cx| {
        let control = page.read(cx).runner().read(cx).control().cloned();
        control.unwrap().report(Progress {
            done: 1,
            total: Some(4),
            text: "1 of 4 lines".to_owned(),
        });
    });
    desk.wait(Duration::from_millis(200));
    let label = desk.start(|window, _| window.find("progress").label().map(str::to_owned));
    assert_eq!(label.as_deref(), Some("1 of 4 lines"));

    desk.press("cmd-.");
    assert_eq!(desk.outcome(), Outcome::Stopped);
    assert!(!desk.has("stop"));
    assert!(held.run_next());
    desk.wait(DELAY);
    assert_eq!(
        desk.outcome(),
        Outcome::Stopped,
        "the late result is unwanted"
    );
    desk.start(|window, cx| window.click("run-again", cx));
    assert!(held.run_next());
    desk.wait(DELAY);
    assert_eq!(desk.text().as_deref(), Some("SLOW"));
}

#[gpui_kit::test]
fn a_second_return_after_a_button_disappeared_has_no_effect(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("letters");
    let held = desk.cx.update(Held::install);
    desk.change("source", "slow");
    desk.wait(Duration::from_millis(600));
    desk.tab_to("Stop");
    desk.press("enter");
    assert_eq!(desk.outcome(), Outcome::Stopped);
    desk.press("enter");
    assert_eq!(desk.input().text("source"), "slow");
    assert_eq!(desk.outcome(), Outcome::Stopped);
    // The keys of the window still work.
    desk.press("cmd-n");
    assert_eq!(desk.tool(), None);
    assert!(held.run_next());
}

#[gpui_kit::test]
fn a_value_of_a_result_goes_to_another_tool(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("letters");
    desk.fill("source", "ruler");
    desk.shell(|shell, window, cx| shell.use_value(Clipping::text("RULER"), window, cx));
    // The tool that knows the value is the first one. The other tools follow.
    desk.press("down");
    desk.press("down");
    desk.press("enter");
    assert_eq!(desk.tool(), Some("lookup"));
    assert_eq!(desk.input().text("name"), "RULER");
    let steps = desk.cx.update(|cx| {
        let steps = desk.shell.read(cx).trail().read(cx).steps();
        steps.iter().map(|step| step.tool).collect::<Vec<_>>()
    });
    assert_eq!(steps, ["letters", "lookup"]);
    desk.click(("step", 0_usize));
    assert_eq!(desk.tool(), Some("letters"));
    assert_eq!(desk.text().as_deref(), Some("RULER"));
}

#[gpui_kit::test]
fn the_width_and_the_fields_decide_the_arrangement(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let window = desk.window;
    let is_beside = |desk: &mut Desk| {
        desk.start(|window, _| {
            let (page, result) = (window.find("page"), window.find("result"));
            result.bounds().left() > page.bounds().left()
        })
    };
    for (tool, width, expected) in [
        ("letters", 1_200., true),
        ("letters", 700., false),
        ("compare", 1_200., false),
        ("dice", 1_200., false),
    ] {
        let size = gpui_kit::size(gpui_kit::px(width), gpui_kit::px(700.));
        desk.cx.simulate_window_resize(window, size);
        desk.open(tool);
        assert_eq!(is_beside(&mut desk), expected, "{tool} at {width}");
    }
}

#[gpui_kit::test]
fn a_large_field_uses_the_height_of_the_page(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("letters");
    desk.start(|window, _| {
        let page = window.find("page").bounds();
        let field = window.find("source-field").bounds();
        assert!(field.size.height > page.size.height * 0.8);
    });
}

#[gpui_kit::test]
fn a_file_from_outside_shows_its_tools(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("dice");
    let files = Clipping::Paths(vec!["/missing/a.txt".into()]);
    desk.shell(|shell, window, cx| shell.receive(files, window, cx));
    assert_eq!(desk.tool(), None);
    desk.click(("start-row", 0_usize));
    assert_eq!(desk.tool(), Some("copies"));
    assert_eq!(desk.input().paths("files").len(), 1);
}

#[gpui_kit::test]
fn the_page_explains_that_a_run_waits(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("letters");
    let held = desk.cx.update(Held::install);
    for number in 0..=MAX_UNFINISHED {
        desk.fill("source", number.to_string());
    }
    assert_eq!(held.count(), MAX_UNFINISHED);
    let label = desk.start(|window, _| window.find("progress").label().map(str::to_owned));
    let text = "Kogu waits for the end of an earlier run.";
    assert_eq!(label.as_deref(), Some(text));
    while held.run_next() {
        desk.wait(DELAY);
    }
    assert_eq!(desk.text(), Some(MAX_UNFINISHED.to_string()));
}
