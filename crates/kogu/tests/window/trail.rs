//! The folding ruler with the connected tools.

use kogu_tool::Clipping;

use super::*;

impl Desk<'_> {
    /// Uses a value in the first tool of the list whose name matches.
    fn connect(&mut self, value: &str, search: &str) {
        self.shell(|shell, window, cx| shell.use_value(Clipping::text(value), window, cx));
        self.act(|window, cx| window.input(search, cx));
        self.press("enter");
    }

    /// Returns the tools of the trail, and the position of the present one.
    fn trail(&mut self) -> (Vec<&'static str>, Option<usize>) {
        self.cx.update(|cx| {
            let trail = self.shell.read(cx).trail().read(cx);
            let tools = trail.steps().iter().map(|step| step.tool).collect();
            (tools, trail.present())
        })
    }
}

#[gpui_kit::test]
fn a_click_returns_to_a_step_and_a_new_tool_replaces_the_later_steps(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("letters");
    desk.fill("source", "first");
    assert!(!desk.has("trail"));
    desk.connect("second", "comparison");
    desk.connect("third", "lookup");
    assert_eq!(
        desk.trail(),
        (vec!["letters", "compare", "lookup"], Some(2))
    );
    assert!(desk.has("trail"));

    // The step keeps the values from the time when the user leaves it.
    desk.fill("name", "changed");
    desk.click(("step", 0_usize));
    assert_eq!(desk.tool(), Some("letters"));
    assert_eq!(desk.input().text("source"), "first");
    assert_eq!(desk.trail().1, Some(0));
    desk.click(("step", 2_usize));
    assert_eq!(desk.input().text("name"), "changed");

    // A click on the present step keeps the present values.
    desk.fill("name", "again");
    desk.click(("step", 2_usize));
    assert_eq!(desk.input().text("name"), "again");

    desk.click(("step", 1_usize));
    assert_eq!(desk.input().text("left"), "second");
    desk.connect("fourth", "case");
    assert_eq!(
        desk.trail(),
        (vec!["letters", "compare", "letters"], Some(2))
    );
    assert_eq!(desk.input().text("source"), "fourth");
    desk.click(("step", 0_usize));
    assert_eq!(desk.input().text("source"), "first");
}

#[gpui_kit::test]
fn a_value_from_an_earlier_result_returns_to_its_input(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("letters");
    desk.connect("first.example.com", "lookup");
    // The second connection replaces the later step, and adds no second step for the tool.
    for _ in 0..2 {
        desk.click("run");
        desk.fill("name", "second.example.com");
        assert!(desk.has("earlier"));
        desk.connect("192.0.2.1", "comparison");
        let steps = vec!["letters", "lookup", "compare"];
        assert_eq!(desk.trail(), (steps, Some(2)));
        desk.click(("step", 1_usize));
        assert_eq!(desk.tool(), Some("lookup"));
        assert_eq!(desk.input().text("name"), "first.example.com");
    }
    // Without a result, the step has the present values.
    desk.fill("name", "third.example.com");
    desk.connect("192.0.2.1", "comparison");
    desk.click(("step", 1_usize));
    assert_eq!(desk.input().text("name"), "third.example.com");
}

#[gpui_kit::test]
fn the_trail_keeps_the_last_steps(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("dice");
    for number in 0..9 {
        let tool = if number % 2 == 0 { "case" } else { "lookup" };
        desk.connect(&format!("value{number}"), tool);
    }
    let (tools, present) = desk.trail();
    assert_eq!((tools.len(), present), (8, Some(7)));
    assert!(!tools.contains(&"dice"), "the oldest step disappears");
    desk.click(("step", 0_usize));
    assert_eq!(desk.input().text("name"), "value1");
}

#[gpui_kit::test]
fn another_tool_starts_another_trail(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("letters");
    desk.connect("a", "lookup");
    desk.open("dice");
    assert_eq!(desk.trail(), (vec!["letters", "lookup"], None));
    desk.open("lookup");
    assert_eq!(desk.trail().1, Some(1));
    desk.open("dice");
    desk.connect("b", "case");
    assert_eq!(desk.trail().0, ["dice", "letters"]);
    // The start page also has no step.
    desk.press("cmd-n");
    assert_eq!(desk.trail().1, None);
}

#[gpui_kit::test]
fn the_keyboard_and_voice_over_know_the_steps(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("letters");
    let secret = Clipping::Text {
        text: "hunter2".into(),
        is_secret: true,
    };
    desk.shell(|shell, window, cx| shell.use_value(secret, window, cx));
    desk.act(|window, cx| window.input("lookup", cx));
    desk.press("enter");
    let labels = desk.start(|window, _| {
        [0_usize, 1].map(|step| window.find(("step", step)).label().map(str::to_owned))
    });
    assert_eq!(labels[0].as_deref(), Some("Letter case"));
    assert_eq!(labels[1].as_deref(), Some("Name lookup, present step"));
    // The first focus after the last field of the page is the first step.
    for _ in 0..20 {
        let is_step = |window: &mut Window, _: &mut App| {
            window.find(("step", 0_usize)).focused() == Some(true)
        };
        if desk.start(is_step) {
            break;
        }
        desk.press("tab");
    }
    desk.press("enter");
    assert_eq!(desk.tool(), Some("letters"));
}

#[gpui_kit::test]
fn a_new_step_opens_in_a_short_time(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("letters");
    let input = Input::new("").with("name", "a");
    let shell = desk.shell.clone();
    desk.start(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.connect_tool("lookup", input, window, cx)
        });
    });
    let is_opening = |desk: &mut Desk<'_>| {
        let trail = desk.cx.update(|cx| desk.shell.read(cx).trail().clone());
        desk.cx.update(|cx| trail.read(cx).is_opening())
    };
    assert!(is_opening(&mut desk));
    desk.wait(Duration::from_millis(200));
    assert!(!is_opening(&mut desk));
}
