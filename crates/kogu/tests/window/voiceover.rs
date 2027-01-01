//! The texts that VoiceOver reads.

use gpui_kit::VisualTestContext;
use kogu_ui::notices;

use super::*;

impl Desk<'_> {
    /// Returns the names, the values, and the descriptions in the accessibility tree.
    fn spoken(&mut self) -> Vec<String> {
        VisualTestContext::from_window(self.window, self.cx).simulate_accessibility_activation();
        let tree = self.start(|window, _| window.debug_a11y_tree_json().unwrap());
        let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
        let nodes = tree["nodes"].as_object().unwrap().values();
        nodes
            .flat_map(|node| {
                ["label", "value", "description"].map(|key| node["aria"][key].as_str())
            })
            .flatten()
            .map(str::to_owned)
            .collect()
    }

    fn expect_spoken(&mut self, texts: &[&str]) {
        let spoken = self.spoken();
        for text in texts {
            assert!(
                spoken.iter().any(|other| other == text),
                "VoiceOver does not read {text:?}: {spoken:#?}"
            );
        }
    }
}

#[gpui_kit::test]
fn voiceover_reads_the_texts_of_the_start_page(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.expect_spoken(&[
        "Examples",
        "Find a tool",
        "⌘K",
        "Fill from the clipboard",
        "⇧⌘V",
    ]);
}

#[gpui_kit::test]
fn voiceover_reads_the_texts_of_a_tool(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("lookup");
    desk.expect_spoken(&[
        "Contacts the DNS server of this Mac.",
        "Name",
        "Find the address of a name",
    ]);

    desk.open("letters");
    desk.fill("source", "stop!");
    desk.expect_spoken(&[
        "Style",
        "Text",
        "5 characters, 1 line",
        "The text has an exclamation mark.",
        "Remove the exclamation mark.",
    ]);
}

#[gpui_kit::test]
fn voiceover_reads_the_rows_of_the_command_list(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("letters");
    desk.search("load example");
    desk.expect_spoken(&["Load example, ⌥⌘E, Commands"]);
    desk.press("escape");
    desk.search("dice");
    desk.expect_spoken(&["Dice, Throw dice, Tools"]);
}

#[gpui_kit::test]
fn voiceover_reads_the_explanations_and_the_messages(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.press("cmd-,");
    desk.expect_spoken(&["Colors", "The colors of the window."]);
    desk.press("escape");
    desk.start(|window, cx| {
        notices::show_error("Could not save a.txt", "The disk is full.", window, cx);
    });
    desk.expect_spoken(&["Could not save a.txt", "The disk is full."]);
}
