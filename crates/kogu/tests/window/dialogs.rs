//! The settings, the list of the keys, and the information about the app.

use gpui_kit::{Role, test::TestQueryExt as _};

use super::*;

impl Desk<'_> {
    /// Selects an appearance by its position.
    fn select_appearance(&mut self, position: usize) {
        self.act(|window, cx| window.within("appearance").click(position, cx));
    }
}

#[gpui_kit::test]
fn the_settings_change_at_once(cx: &mut TestAppContext) {
    let values = Values {
        recent: vec!["dice".into()],
        ..Values::default()
    };
    let mut desk = Desk::with(tools::all(), values, cx);
    desk.press("cmd-,");
    assert!(desk.has_dialog());
    desk.select_appearance(2);
    assert_eq!(desk.settings().appearance, Appearance::Dark);
    desk.select_appearance(0);
    assert_eq!(desk.settings().appearance, Appearance::System);
    desk.click("larger-text");
    assert_eq!(desk.settings().text_size, 17);
    desk.click("smaller-text");
    desk.click("smaller-text");
    assert_eq!(desk.settings().text_size, 15);
    desk.click("wrap-lines");
    assert!(!desk.settings().wraps_lines);
    desk.click("clear-recent");
    assert!(desk.settings().recent.is_empty());
    let is_disabled = desk.start(|window, _| window.find("clear-recent").disabled());
    assert_eq!(is_disabled, Some(true));
    desk.press("escape");
    assert!(!desk.has_dialog());
}

#[gpui_kit::test]
fn the_keyboard_operates_the_settings(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.press("cmd-,");
    // The first control has the focus, and the arrow keys select another tab.
    for _ in 0..12 {
        desk.press("tab");
        let has_focus =
            |window: &mut Window, _: &mut App| window.find("wrap-lines").focused() == Some(true);
        if desk.start(has_focus) {
            break;
        }
    }
    desk.press("space");
    assert!(!desk.settings().wraps_lines);
}

#[gpui_kit::test]
fn the_list_contains_keys_of_every_section(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.press("cmd-/");
    let labels: Vec<String> = desk.start(|window, _| {
        let rows = window.find_all_by_role(Role::ListItem);
        rows.iter()
            .filter_map(|row| row.label().map(str::to_owned))
            .collect()
    });
    for expected in [
        "New value from clipboard: ⇧⌘V",
        "Find a tool: ⌘K",
        "Run: ⌘⏎",
        "Next mode: ⌃Tab",
        "Undo: ⌘Z",
        "Redo: ⇧⌘Z",
        "Save as…: ⇧⌘S",
        "Go to…: ⌘L",
        "Quit Kogu: ⌘Q",
    ] {
        assert!(labels.iter().any(|label| label == expected), "{labels:?}");
    }
    desk.press("escape");
    assert!(!desk.has_dialog());
}

#[gpui_kit::test]
fn the_information_shows_the_version(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.act(|window, cx| window.dispatch_action(Box::new(kogu::actions::About), cx));
    assert!(desk.has_dialog());
    assert!(desk.has("website"));
    // The tests run outside a bundle, so the file of the libraries is missing.
    assert!(!desk.has("libraries"));
    let version = concat!("Version ", env!("CARGO_PKG_VERSION"));
    let label = desk.start(|window, _| window.find("version").label().map(str::to_owned));
    assert!(label.is_some_and(|label| label.starts_with(version)));
}
