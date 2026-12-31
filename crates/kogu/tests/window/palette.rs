//! The list with the tools and the commands.

use gpui_kit::{Role, test::TestQueryExt as _};
use kogu::work::Held;
use kogu_tool::Clipping;

use super::*;

impl Desk<'_> {
    /// Opens the list, and types a text.
    pub fn search(&mut self, text: &str) {
        self.press("cmd-k");
        self.act(|window, cx| window.input(text, cx));
    }

    /// Returns whether the list shows a row with a name.
    pub fn lists(&mut self, name: &str) -> bool {
        self.start(|window, _| {
            let rows = window.find_all_by_role(Role::ListBoxOption);
            rows.iter().any(|row| row.label() == Some(name))
        })
    }

    fn uses(&mut self, clipping: Clipping) {
        self.shell(|shell, window, cx| shell.use_value(clipping, window, cx));
    }
}

#[gpui_kit::test]
fn the_list_runs_a_command(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.search("dark");
    desk.press("enter");
    assert!(!desk.has_dialog());
    assert_eq!(desk.settings().appearance, Appearance::Dark);

    desk.open("letters");
    desk.search("load example");
    desk.press("enter");
    assert!(desk.text().unwrap().starts_with("THE FOLDING RULER"));
    desk.search("copy result");
    desk.press("enter");
    let copied = desk.cx.read_from_clipboard().and_then(|item| item.text());
    assert!(copied.unwrap().starts_with("THE FOLDING RULER"));
    desk.search("next mode");
    desk.press("enter");
    assert_eq!(desk.input().mode(), "lower");
}

#[gpui_kit::test]
fn the_list_contains_only_the_possible_commands(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.search("load example");
    assert!(!desk.lists("Load example"), "the start page has no form");
    desk.press("escape");
    desk.open("dice");
    desk.search("mode");
    assert!(!desk.lists("Next mode"), "the tool has one mode");
    desk.press("escape");
    desk.open("letters");
    desk.search("copy");
    assert!(!desk.lists("Copy result"), "the tool has no result");
    desk.press("escape");
    desk.search("mode");
    assert!(desk.lists("Next mode"));
    assert!(!desk.lists("Stop"));
}

#[gpui_kit::test]
fn a_typed_value_opens_in_its_tool(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.search("example.com");
    assert!(desk.lists("Open as A domain name in Name lookup"));
    desk.press("enter");
    assert_eq!(desk.tool(), Some("lookup"));
    assert_eq!(desk.input().text("name"), "example.com");

    // Every text is possible for a tool, so a search shows no value.
    desk.search("dice");
    assert!(!desk.lists("Open as A text in Letter case"));
    desk.press("enter");
    assert_eq!(desk.tool(), Some("dice"));
    desk.search("nothing has the name");
    assert!(desk.lists("Open as A text in Letter case"));
    desk.press("enter");
    assert_eq!(desk.input().text("source"), "nothing has the name");
}

#[gpui_kit::test]
fn the_rows_for_a_value_belong_to_the_present_text(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let held = desk.cx.update(Held::install);
    // No tool and no command has a name with a dot.
    desk.press("cmd-k");
    desk.act(|window, cx| window.input("a.b", cx));
    assert!(!desk.lists("Open as A domain name in Name lookup"));
    while held.run_next() {
        desk.wait(DELAY);
    }
    assert!(desk.lists("Open as A domain name in Name lookup"));
    // The answer for the earlier text must not stay.
    desk.act(|window, cx| window.input(" c", cx));
    assert!(!desk.lists("Open as A domain name in Name lookup"));
}

#[gpui_kit::test]
fn a_value_opens_in_the_tools_that_accept_it(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("letters");
    desk.uses(Clipping::text("example.com"));
    assert!(desk.lists("Name lookup"));
    assert!(!desk.lists("Copies"), "the tool has no field for a text");
    assert!(!desk.lists("Settings…"), "a value is for tools only");
    desk.press("enter");
    assert_eq!(desk.tool(), Some("lookup"));
    assert_eq!(desk.input().text("name"), "example.com");

    let file = std::env::temp_dir().join("kogu-missing.txt");
    desk.uses(Clipping::Paths(vec![file.clone()]));
    assert!(desk.lists("Copies"));
    assert!(!desk.lists("Letter case"));
    desk.press("enter");
    assert_eq!(desk.input().paths("files"), [file]);

    // The list has no tool for an image without a format.
    desk.uses(Clipping::Picture(vec![1].into()));
    desk.press("enter");
    assert!(desk.has_dialog());
    desk.press("escape");
    assert_eq!(desk.tool(), Some("copies"));
}

#[gpui_kit::test]
fn the_list_explains_that_the_next_tool_shows_a_secret(cx: &mut TestAppContext) {
    const NOTE: &str = "The next tool shows the secret text.";
    let mut desk = Desk::new(cx);
    let has_note = |desk: &mut Desk<'_>| {
        // The label is the text for VoiceOver.
        let note = desk.start(|window, _| window.try_find("secret-note"));
        note.is_some_and(|note| note.label() == Some(NOTE))
    };
    desk.press("cmd-k");
    assert!(!has_note(&mut desk));
    desk.press("escape");
    desk.uses(Clipping::text("hunter2"));
    assert!(!has_note(&mut desk));
    desk.press("escape");

    desk.uses(Clipping::Text {
        text: "hunter2".to_owned(),
        is_secret: true,
    });
    assert!(has_note(&mut desk));
    let texts = desk.start(|window, _| gpui_kit::base::test_support::texts(window));
    assert!(texts.iter().all(|text| !text.text().contains("hunter2")));
    // The list still works from the keyboard.
    desk.act(|window, cx| window.input("letter", cx));
    assert!(has_note(&mut desk));
    desk.press("enter");
    assert_eq!(desk.tool(), Some("letters"));
    assert_eq!(desk.input().text("source"), "hunter2");
}
