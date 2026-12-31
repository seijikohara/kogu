//! The list of the tools, the search, and the settings.

use kogu::{
    runner::SLOW_AFTER,
    ui::sidebar::{Key, Section},
    work::Held,
};
use kogu_tool::Group;

use super::*;

impl Desk<'_> {
    fn keys(&mut self) -> Vec<Key> {
        self.cx
            .update(|cx| self.shell.read(cx).sidebar().read(cx).keys(cx))
    }

    /// Clicks the row of a tool or of a section.
    fn click_row(&mut self, key: Key) {
        let position = self.keys().iter().position(|row| *row == key).unwrap();
        self.click(("row", position));
    }

    /// Returns the words that VoiceOver reads for a row.
    fn row_label(&mut self, key: Key) -> String {
        let position = self.keys().iter().position(|row| *row == key).unwrap();
        self.label(("row", position))
    }

    fn cursor(&mut self) -> Option<Key> {
        self.cx
            .update(|cx| self.shell.read(cx).sidebar().read(cx).cursor())
    }
}

const fn row(group: Group, tool: &'static str) -> Key {
    Key {
        section: Section::Tools(group),
        tool: Some(tool),
    }
}

const fn title(section: Section) -> Key {
    Key {
        section,
        tool: None,
    }
}

#[gpui_kit::test]
fn the_list_has_the_groups_with_a_tool_in_a_fixed_order(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let groups: Vec<Section> = desk
        .keys()
        .iter()
        .filter(|key| key.tool.is_none())
        .map(|key| key.section)
        .collect();
    let expected = [Group::Text, Group::Numbers, Group::Network, Group::Files];
    assert_eq!(groups, expected.map(Section::Tools));
    desk.click_row(row(Group::Network, "lookup"));
    assert_eq!(desk.tool(), Some("lookup"));
}

#[gpui_kit::test]
fn a_section_closes_and_opens(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let text = title(Section::Tools(Group::Text));
    desk.click_row(text);
    assert!(!desk.keys().contains(&row(Group::Text, "letters")));
    desk.click_row(text);
    assert!(desk.keys().contains(&row(Group::Text, "letters")));
}

#[gpui_kit::test]
fn the_keyboard_operates_the_list(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.press("alt-cmd-f");
    assert_eq!(desk.cursor(), Some(title(Section::Tools(Group::Text))));
    desk.press("down");
    desk.press("down");
    desk.press("enter");
    assert_eq!(desk.tool(), Some("compare"));
    desk.press("alt-cmd-f");
    desk.press("left");
    assert_eq!(desk.cursor(), Some(title(Section::Tools(Group::Text))));
    assert!(desk.keys().contains(&row(Group::Text, "letters")));
    desk.press("left");
    assert!(!desk.keys().contains(&row(Group::Text, "letters")));
    desk.press("right");
    desk.press("down");
    assert_eq!(desk.cursor(), Some(row(Group::Text, "letters")));
    desk.press("up");
    desk.press("up");
    assert_eq!(desk.cursor(), Some(title(Section::Tools(Group::Text))));
}

#[gpui_kit::test]
fn a_favorite_is_at_the_top_of_the_list(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("dice");
    desk.click("favorite");
    let favorite = Key {
        section: Section::Favorites,
        tool: Some("dice"),
    };
    assert_eq!(desk.keys()[..2], [title(Section::Favorites), favorite]);
    desk.open("letters");
    desk.click_row(favorite);
    assert_eq!(desk.tool(), Some("dice"));
    desk.press("cmd-d");
    assert_eq!(desk.keys()[0], title(Section::Tools(Group::Text)));
}

#[gpui_kit::test]
fn the_search_opens_a_tool(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.click("find-tool");
    assert!(desk.has_dialog());
    desk.act(|window, cx| window.input("dns", cx));
    desk.press("enter");
    assert!(!desk.has_dialog());
    assert_eq!(desk.tool(), Some("lookup"));
    desk.press("cmd-k");
    assert!(desk.has_dialog());
    desk.press("escape");
    assert!(!desk.has_dialog());
    assert_eq!(desk.tool(), Some("lookup"));
}

#[gpui_kit::test]
fn the_commands_change_the_settings(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.press("cmd-\\");
    assert!(desk.settings().hides_sidebar);
    assert!(!desk.has("find-tool"));
    desk.press("alt-cmd-f");
    assert!(!desk.settings().hides_sidebar, "the list needs the sidebar");
    desk.press("cmd-=");
    assert_eq!(desk.settings().text_size, 17);
    desk.press("cmd-0");
    assert_eq!(desk.settings().text_size, 16);
    desk.press("alt-cmd-w");
    assert!(!desk.settings().wraps_lines);
}

#[gpui_kit::test]
fn the_window_remembers_the_recent_tools_and_forgets_removed_ones(cx: &mut TestAppContext) {
    let values = Values {
        favorites: vec!["removed".into(), "dice".into()],
        recent: vec!["removed".into()],
        ..Values::default()
    };
    let mut desk = Desk::with(tools::all(), values, cx);
    desk.open("letters");
    desk.open("removed");
    assert_eq!(desk.tool(), Some("letters"));
    desk.open("dice");
    assert_eq!(desk.settings().recent, ["dice", "letters"]);
    assert_eq!(desk.settings().favorites, ["dice"]);
}

#[gpui_kit::test]
fn a_tool_that_still_runs_has_a_mark(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("lookup");
    desk.press("alt-cmd-e");
    let held = desk.cx.update(Held::install);
    desk.start(|window, cx| window.click("run", cx));
    let key = row(Group::Network, "lookup");
    assert_eq!(desk.row_label(key), "Name lookup", "the tool is still fast");
    desk.wait(SLOW_AFTER);
    desk.open("letters");
    assert_eq!(desk.row_label(key), "Name lookup, running");
    assert!(desk.has("running-lookup") && !desk.has("active-lookup"));
    assert!(held.run_next());
    desk.wait(DELAY);
    assert_eq!(desk.row_label(key), "Name lookup");
    assert!(!desk.has("running-lookup"));
}
