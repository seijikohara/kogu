//! The page for a value without a tool.

use gpui_kit::{ClipboardItem, Image, ImageFormat};
use kogu::work::Held;
use kogu_tool::Clipping;

use super::*;

impl Desk<'_> {
    /// Types a text at the focus.
    fn write(&mut self, text: &str) {
        self.act(|window, cx| window.input(text, cx));
    }

    /// Returns the tools that the start page shows for the value.
    fn found(&mut self) -> Vec<&'static str> {
        self.cx.update(|cx| {
            let start = self.shell.read(cx).start().read(cx);
            let found = start.recognizer().read(cx).found();
            found.iter().map(|found| found.tool.info().id).collect()
        })
    }

    /// Returns the names of the visible rows.
    fn rows(&mut self) -> Vec<String> {
        self.start(|window, _| {
            (0..20)
                .map_while(|position: usize| window.try_find(("start-row", position)))
                .filter_map(|row| row.label().map(str::to_owned))
                .collect()
        })
    }
}

fn only(id: &str) -> Vec<Box<dyn Tool>> {
    let mut tools = tools::all();
    tools.retain(|tool| tool.info().id == id);
    tools
}

#[gpui_kit::test]
fn return_opens_the_first_tool_for_a_typed_value(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.write("example.com");
    assert_eq!(desk.found(), ["lookup", "letters"]);
    assert_eq!(
        desk.rows(),
        ["Name lookup: A domain name", "Letter case: A text"]
    );
    desk.press("enter");
    assert_eq!(desk.tool(), Some("lookup"));
    assert_eq!(desk.input().text("name"), "example.com");
}

#[gpui_kit::test]
fn the_arrow_keys_and_a_click_select_another_tool(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.write("example.com");
    desk.press("down");
    desk.press("down");
    desk.press("enter");
    assert_eq!(desk.tool(), Some("letters"));
    assert_eq!(desk.input().text("source"), "example.com");

    // The value stays for another tool, and new text replaces it.
    desk.press("cmd-n");
    assert_eq!(desk.found(), ["lookup", "letters"]);
    desk.click(("start-row", 0_usize));
    assert_eq!(desk.tool(), Some("lookup"));
    desk.press("cmd-n");
    desk.write("Ruler");
    assert_eq!(desk.found(), ["letters"]);
    desk.press("down");
    desk.press("up");
    desk.press("enter");
    assert_eq!(desk.input().text("source"), "Ruler");
}

#[gpui_kit::test]
fn the_caret_moves_in_a_value_with_several_lines(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.write("example.com");
    desk.press("shift-enter");
    desk.write("two");
    assert_eq!(desk.tool(), None, "Shift and Return add a line");
    desk.press("up");
    desk.press("cmd-right");
    desk.write("!");
    desk.press("enter");
    assert_eq!(desk.input().text("source"), "example.com!\ntwo");
}

#[gpui_kit::test]
fn return_waits_for_the_tools_of_the_present_value(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.write("example.com");
    let held = desk.cx.update(Held::install);
    desk.write("/a b");
    desk.press("enter");
    assert_eq!(desk.tool(), None, "the list belongs to the earlier value");
    // The change of the value removes the order to open a tool.
    desk.write("c");
    while held.run_next() {
        desk.wait(DELAY);
    }
    assert_eq!(desk.tool(), None);
    assert_eq!(desk.found(), ["letters"]);

    desk.write("d");
    desk.press("enter");
    while held.run_next() {
        desk.wait(DELAY);
    }
    assert_eq!(desk.tool(), Some("letters"));
    assert_eq!(desk.input().text("source"), "example.com/a bcd");
}

#[gpui_kit::test]
fn an_empty_page_offers_the_favorites_the_recent_tools_and_examples(cx: &mut TestAppContext) {
    let values = Values {
        favorites: vec!["dice".into()],
        recent: vec!["copies".into(), "dice".into()],
        ..Values::default()
    };
    let mut desk = Desk::with(tools::all(), values, cx);
    // Each example is from another group.
    assert_eq!(
        desk.rows(),
        [
            "Dice",
            "Copies",
            "Letter case: Change the case of the letters",
            "Name lookup: Find the address of a name"
        ]
    );
    desk.press("enter");
    assert_eq!(desk.tool(), None, "no row has the selection yet");
    for _ in 0..3 {
        desk.press("down");
    }
    desk.press("enter");
    assert_eq!(desk.tool(), Some("letters"));
    assert!(desk.text().unwrap().starts_with("THE FOLDING RULER"));

    desk.press("cmd-n");
    desk.click(("start-row", 0_usize));
    assert_eq!(desk.tool(), Some("dice"));
}

#[gpui_kit::test]
fn a_favorite_keeps_its_values(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("letters");
    desk.fill("source", "ruler");
    desk.press("cmd-d");
    desk.press("cmd-n");
    desk.click(("start-row", 0_usize));
    assert_eq!(desk.input().text("source"), "ruler");
}

#[gpui_kit::test]
fn the_clipboard_fills_the_page_from_a_tool(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("dice");
    desk.press("shift-cmd-v");
    assert_eq!(desk.tool(), Some("dice"), "the clipboard is empty");
    let text = ClipboardItem::new_string("Ruler".to_owned());
    desk.cx.write_to_clipboard(text);
    desk.press("shift-cmd-v");
    assert_eq!(desk.tool(), None);
    assert_eq!(desk.found(), ["letters"]);
    desk.press("escape");
    assert_eq!(desk.found(), Vec::<&str>::new());
    desk.press("cmd-v");
    desk.press("enter");
    assert_eq!(desk.input().text("source"), "Ruler");
}

#[gpui_kit::test]
fn files_and_images_are_in_the_place_of_the_text(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.write("Ruler");
    let files = Clipping::Paths(vec!["/missing/a.txt".into(), "/missing/b.txt".into()]);
    desk.shell(|shell, window, cx| shell.receive(files, window, cx));
    assert!(desk.has("start-value"));
    assert_eq!(desk.found(), ["copies"]);

    let image = Image::from_bytes(ImageFormat::Png, vec![1, 2, 3]);
    desk.cx.write_to_clipboard(ClipboardItem::new_image(&image));
    desk.press("cmd-v");
    assert_eq!(desk.found(), Vec::<&str>::new());
    assert!(desk.has("unknown-value"));
    assert!(!desk.has("choose-tool"), "no tool accepts the image");
    desk.press("enter");
    assert_eq!(desk.tool(), None);

    desk.press("backspace");
    assert!(!desk.has("start-value"));
    desk.write("Ruler");
    assert_eq!(desk.found(), ["letters"]);
}

#[gpui_kit::test]
fn a_secret_stays_hidden(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let secret = Clipping::Text {
        text: "hunter2".into(),
        is_secret: true,
    };
    desk.shell(|shell, window, cx| shell.receive(secret, window, cx));
    let label = desk.start(|window, _| window.find("start-value").label().map(str::to_owned));
    assert_eq!(label.as_deref(), Some("A secret text"));
    desk.press("enter");
    assert_eq!(desk.input().text("source"), "hunter2");
}

#[gpui_kit::test]
fn an_unknown_text_can_go_to_a_selected_tool(cx: &mut TestAppContext) {
    let mut desk = Desk::with(only("lookup"), Values::default(), cx);
    desk.write("localhost");
    assert!(desk.has("unknown-value"));
    desk.click("choose-tool");
    assert!(desk.has_dialog());
    desk.press("enter");
    assert_eq!(desk.tool(), Some("lookup"));
    assert_eq!(desk.input().text("name"), "localhost");
}

/// The search of an editor is slow in a long line, and Escape removes the value.
#[gpui_kit::test]
fn the_field_has_no_search(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.write("Ruler");
    let field = desk.act(|window, cx| window.focused_input(cx));
    let field = field.unwrap().as_editor().unwrap().clone();
    desk.press("cmd-f");
    assert!(!desk.cx.update(|cx| field.read(cx).search_session().open));
    // The focus stays in the field.
    desk.write("s");
    desk.press("enter");
    assert_eq!(desk.input().text("source"), "Rulers");
}
