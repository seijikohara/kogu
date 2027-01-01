//! The list of the tools, the search, and the settings.

use gpui_kit::{Role, VisualTestContext, point, px, test::TestQueryExt as _};
use kogu::{runner::SLOW_AFTER, work::Held};
use kogu_tool::Group;

use super::*;

/// A row of the list. A favorite tool has two rows.
#[derive(Debug)]
struct Row {
    section: String,
    /// `None` is the title of the section.
    tool: Option<String>,
    is_selected: bool,
    is_visible: bool,
    id: ElementId,
}

impl Desk<'_> {
    /// Returns the rows that VoiceOver reads, from the top to the bottom.
    fn list(&mut self) -> Vec<Row> {
        let items = self.start(|window, _| window.find_all_by_role(Role::TreeItem));
        let mut section = String::new();
        let rows = items.iter().map(|item| {
            let label = item.label().unwrap().to_owned();
            let is_title = item.expanded().is_some();
            // VoiceOver on macOS reads the state only as a part of the name.
            if let Some(is_open) = item.expanded() {
                let state = if is_open { ", expanded" } else { ", collapsed" };
                section = label.strip_suffix(state).unwrap().to_owned();
            }
            Row {
                section: section.clone(),
                tool: (!is_title).then_some(label),
                is_selected: item.selected() == Some(true),
                is_visible: item.visible(),
                id: item.path().iter().rev().nth(1).unwrap().clone(),
            }
        });
        rows.collect()
    }

    /// Returns the names of the tools in a section.
    fn tools_in(&mut self, section: &str) -> Vec<String> {
        let rows = self.list();
        let rows = rows.into_iter().filter(|row| row.section == section);
        rows.filter_map(|row| row.tool).collect()
    }

    /// Returns the sections and the names of the rows with the selection.
    fn selected(&mut self) -> Vec<(String, String)> {
        let rows = self.list().into_iter().filter(|row| row.is_selected);
        rows.map(|row| (row.section, row.tool.unwrap_or_default()))
            .collect()
    }

    /// Draws the window, and returns the number of the rows that VoiceOver reads. A user gets
    /// only the changed parts, but [`Self::start`] always draws the complete window.
    fn spoken_rows(&mut self, is_complete: bool) -> usize {
        let tree = self.cx.update_window(self.window, |_, window, cx| {
            if is_complete {
                window.refresh();
            }
            window.draw(cx).clear(cx);
            window.debug_a11y_tree_json()
        });
        let tree = tree.unwrap().expect("VoiceOver reads the window");
        tree.matches("\"TreeItem\"").count()
    }

    /// Clicks the row of a tool, or the title of a section.
    fn click_row(&mut self, section: &str, tool: Option<&str>) {
        let rows = self.list();
        let row = rows
            .iter()
            .find(|row| row.section == section && row.tool.as_deref() == tool)
            .unwrap();
        let id = row.id.clone();
        // The element of a section also contains its tools.
        self.act(|window, cx| window.click_at(id, point(px(12.), px(12.)), cx));
    }
}

/// Returns the row of a tool for a comparison with the selection.
fn row(section: &str, tool: &str) -> [(String, String); 1] {
    [(section.to_owned(), tool.to_owned())]
}

#[gpui_kit::test]
fn the_list_has_the_groups_with_a_tool_in_a_fixed_order(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let rows = desk.list();
    let titles = rows.iter().filter(|row| row.tool.is_none());
    let titles: Vec<&str> = titles.map(|row| row.section.as_str()).collect();
    let expected = [Group::Text, Group::Numbers, Group::Network, Group::Files];
    assert_eq!(titles, expected.map(Group::label));
    desk.click_row(Group::Network.label(), Some("Name lookup"));
    assert_eq!(desk.tool(), Some("lookup"));
    assert_eq!(desk.selected(), row(Group::Network.label(), "Name lookup"));
}

#[gpui_kit::test]
fn a_section_closes_and_opens(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let text = Group::Text.label();
    let tools = desk.tools_in(text);
    assert!(!tools.is_empty());
    desk.click_row(text, None);
    assert!(desk.tools_in(text).is_empty());
    desk.click_row(text, None);
    assert_eq!(desk.tools_in(text), tools);
}

#[gpui_kit::test]
fn a_closed_section_stays_closed(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let text = Group::Text.label();
    // The Left key closes the section without a click.
    desk.press("alt-cmd-f");
    desk.press("left");
    assert!(desk.tools_in(text).is_empty());
    desk.open("lookup");
    assert!(desk.tools_in(text).is_empty());
    desk.press("cmd-\\");
    desk.press("cmd-\\");
    assert!(desk.tools_in(text).is_empty());
    assert!(!desk.tools_in(Group::Network.label()).is_empty());
}

#[gpui_kit::test]
fn the_keyboard_operates_the_list(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let text = Group::Text.label();
    desk.press("alt-cmd-f");
    desk.press("down");
    desk.press("down");
    desk.press("enter");
    assert_eq!(desk.tool(), Some("compare"));
    desk.press("alt-cmd-f");
    desk.press("left");
    assert!(!desk.tools_in(text).is_empty(), "the title has the focus");
    desk.press("left");
    assert!(desk.tools_in(text).is_empty());
    desk.press("right");
    assert!(!desk.tools_in(text).is_empty());
    desk.press("down");
    desk.press("enter");
    assert_eq!(desk.tool(), Some("letters"));
    desk.press("alt-cmd-f");
    desk.press("up");
    desk.press("up");
    desk.press("enter");
    assert!(desk.tools_in(text).is_empty(), "the first row is the title");
}

#[gpui_kit::test]
fn the_list_starts_at_the_open_tool(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.click_row(Group::Network.label(), Some("Name lookup"));
    desk.open("letters");
    // The row with the last click does not come back.
    desk.press("alt-cmd-f");
    desk.press("enter");
    assert_eq!(desk.tool(), Some("letters"));
    desk.press("alt-cmd-f");
    desk.press("down");
    desk.press("enter");
    assert_eq!(desk.tool(), Some("compare"));
}

#[gpui_kit::test]
fn the_list_scrolls_to_the_open_tool(cx: &mut TestAppContext) {
    let mut desk = Desk::with(kogu::tools(), Values::default(), cx);
    let is_visible = |desk: &mut Desk<'_>, is_first: bool| {
        let rows: Vec<Row> = desk.list();
        let mut tools = rows.iter().filter(|row| row.tool.is_some());
        let row = if is_first {
            tools.next()
        } else {
            tools.next_back()
        };
        row.unwrap().is_visible
    };
    assert!(is_visible(&mut desk, true) && !is_visible(&mut desk, false));
    let last = desk.cx.update(|cx| {
        let catalog = desk.shell.read(cx).catalog();
        let last = catalog.of_group(*Group::ALL.last().unwrap()).last();
        last.unwrap().info().id
    });
    desk.open(last);
    assert!(is_visible(&mut desk, false) && !is_visible(&mut desk, true));
}

#[gpui_kit::test]
fn the_list_shows_the_open_tool_after_it_was_hidden(cx: &mut TestAppContext) {
    let mut desk = Desk::with(kogu::tools(), Values::default(), cx);
    let last = kogu::tools().last().unwrap().info();
    desk.open(last.id);
    for key in ["cmd-\\", "alt-cmd-f"] {
        desk.press("cmd-\\");
        assert!(desk.settings().hides_sidebar);
        desk.press(key);
        let rows = desk.list();
        let row = rows.iter().find(|row| row.is_selected).unwrap();
        assert_eq!(row.tool.as_deref(), Some(last.name));
        assert!(row.is_visible, "{key}");
    }
}

#[gpui_kit::test]
fn voiceover_reads_the_list_after_a_change_of_the_page(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.open("letters");
    VisualTestContext::from_window(desk.window, desk.cx).simulate_accessibility_activation();
    let rows = desk.spoken_rows(true);
    assert!(rows > 0);
    let page = desk.page();
    desk.cx.update(|cx| page.update(cx, |_, cx| cx.notify()));
    assert_eq!(desk.spoken_rows(false), rows);
}

#[gpui_kit::test]
fn a_favorite_is_at_the_top_of_the_list(cx: &mut TestAppContext) {
    const FAVORITES: &str = "Favorites";
    let mut desk = Desk::new(cx);
    desk.open("dice");
    desk.click("favorite");
    assert_eq!(desk.list()[0].section, FAVORITES);
    let favorites = desk.tools_in(FAVORITES);
    assert_eq!(favorites.len(), 1);
    assert_eq!(desk.selected()[0].0, Group::Numbers.label());
    desk.open("letters");
    desk.click_row(FAVORITES, Some(&favorites[0]));
    assert_eq!(desk.tool(), Some("dice"));
    assert_eq!(desk.selected(), row(FAVORITES, &favorites[0]));
    desk.press("cmd-d");
    assert_eq!(desk.list()[0].section, Group::Text.label());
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
    let text = Group::Text.label();
    assert!(!desk.tools_in(text).is_empty());
    desk.press("left");
    assert!(desk.tools_in(text).is_empty(), "the list has the focus");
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
    let network = Group::Network.label();
    let has = |desk: &mut Desk<'_>, name: &str| {
        let names = desk.tools_in(network);
        names.iter().any(|other| other == name)
    };
    assert!(has(&mut desk, "Name lookup"), "the tool is still fast");
    desk.wait(SLOW_AFTER);
    desk.open("letters");
    assert!(has(&mut desk, "Name lookup, running"));
    assert!(desk.has("running-lookup") && !desk.has("active-lookup"));
    assert!(held.run_next());
    desk.wait(DELAY);
    assert!(has(&mut desk, "Name lookup"));
    assert!(!desk.has("running-lookup"));
}
