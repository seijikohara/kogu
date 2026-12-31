//! The settings, the list of the keys, and the information about the app.

use gpui_kit::{Role, test::TestQueryExt as _};

use super::*;

impl Desk<'_> {
    /// Clicks the only element with a role and a label.
    fn click_label(&mut self, role: Role, label: &str) {
        self.act(|window, cx| {
            let elements = window.find_all_by_role(role);
            let mut elements = elements.iter().filter(|other| other.label() == Some(label));
            let position = elements.next().unwrap().bounds().center();
            assert!(elements.next().is_none(), "{label} is not unique");
            window.drag(position, position, cx);
        });
    }

    /// Presses Tab until the element with a label has the focus.
    fn tab_to(&mut self, label: &str) {
        for _ in 0..12 {
            self.press("tab");
            let has_focus = self.start(|window, _| {
                let element = window.try_find_by_label(label);
                element.is_some_and(|element| element.focused() == Some(true))
            });
            if has_focus {
                return;
            }
        }
        panic!("Tab does not reach {label}");
    }

    fn is_wrap_visible(&mut self) -> bool {
        self.start(|window, _| window.try_find_by_label("Wrap long lines").is_some())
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
    desk.click_label(Role::RadioButton, "Dark");
    assert_eq!(desk.settings().appearance, Appearance::Dark);
    desk.click_label(Role::RadioButton, "Match macOS");
    assert_eq!(desk.settings().appearance, Appearance::System);
    desk.click("larger-text");
    assert_eq!(desk.settings().text_size, 17);
    desk.click("smaller-text");
    desk.click("smaller-text");
    assert_eq!(desk.settings().text_size, 15);
    desk.click_label(Role::TreeItem, "Tools");
    desk.click_label(Role::Switch, "Wrap long lines");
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
    desk.act(|window, cx| window.input("long lines", cx));
    // The Return key in the search field keeps the dialog.
    desk.press("enter");
    assert!(desk.has_dialog());
    assert!(desk.is_wrap_visible(), "the search shows the page");
    desk.tab_to("Wrap long lines");
    desk.press("space");
    assert!(!desk.settings().wraps_lines);
    // The command opens no second dialog.
    desk.press("cmd-,");
    desk.press("escape");
    assert!(!desk.has_dialog());
    let has_focus = desk.start(|window, cx| window.focused(cx).is_some());
    assert!(has_focus, "the window has the focus again");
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
