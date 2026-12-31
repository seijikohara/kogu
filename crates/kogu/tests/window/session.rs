//! The tools that stay active between two clicks.

use gpui_kit::{Focusable as _, ScrollDelta, point, px, test::TestQueryExt as _};
use kogu::{
    ui::session::{BATCH, Phase, SLOW_STOP, SessionView, log::LIMIT},
    work::Held,
};
use kogu_tool::{Direction, Event};

use super::{
    sessions::{Chat, Remote},
    *,
};

/// The rows at the end of the list that are not visible after a scroll.
const WHEEL: f32 = 400.;

impl<'a> Desk<'a> {
    /// Opens the window with the connection, and returns the other side of it.
    fn chat(cx: &'a mut TestAppContext) -> (Self, Remote) {
        let remote = Remote::default();
        let mut tools = tools::all();
        tools.push(Box::new(Chat(remote.clone())));
        let mut desk = Self::with(tools, Values::default(), cx);
        desk.open("chat");
        (desk, remote)
    }

    /// Opens the window, and starts the connection.
    fn connected(cx: &'a mut TestAppContext) -> (Self, Remote) {
        let (mut desk, remote) = Self::chat(cx);
        desk.fill("url", "chat://example.com");
        desk.click("start-session");
        assert_eq!(desk.phase(), Phase::Active);
        (desk, remote)
    }

    fn session<R>(&mut self, read: impl FnOnce(&SessionView, &App) -> R) -> R {
        let page = self.page();
        self.cx.update(|cx| {
            let session = page.read(cx).session().read(cx);
            read(session, cx)
        })
    }

    fn phase(&mut self) -> Phase {
        self.session(|session, _| session.phase())
    }

    fn state(&mut self) -> String {
        self.session(|session, _| session.state_text())
    }

    fn unseen(&mut self) -> usize {
        self.session(|session, _| session.unseen())
    }

    /// Returns the titles of the visible part of the log.
    fn titles(&mut self) -> Vec<String> {
        self.session(|session, _| {
            let log = session.log();
            let title = |row| log.at(row).unwrap().title.clone();
            (0..log.rows()).map(title).collect()
        })
    }

    /// Returns the first text of the event in the view.
    fn message(&mut self) -> Option<String> {
        self.session(|session, cx| {
            let report = session.report().read(cx).report()?;
            Some(report.first_text().to_owned())
        })
    }

    pub(super) fn label(&mut self, id: impl Into<ElementId>) -> String {
        self.start(|window, _| window.find(id).label().unwrap_or_default().to_owned())
    }

    fn type_text(&mut self, text: &str) {
        self.act(|window, cx| window.input(text, cx));
    }

    fn draft(&mut self) -> String {
        self.session(|session, cx| session.composer().text().read(cx).value().to_string())
    }

    fn send_many(&mut self, remote: &Remote, count: usize) {
        self.start(|_, _| {
            for number in 0..count {
                remote.message(&format!("message {number}"));
            }
        });
        self.wait(DELAY);
    }
}

#[gpui_kit::test]
fn the_events_of_a_connection_appear(cx: &mut TestAppContext) {
    let (mut desk, remote) = Desk::connected(cx);
    assert!(
        desk.state().starts_with("Connected since "),
        "{}",
        desk.state()
    );
    assert!(desk.has("stop-session") && !desk.has("start-session"));
    desk.start(|_, _| remote.message("hello"));
    assert_eq!(desk.titles(), ["Connected"], "the view collects the events");
    desk.wait(BATCH);
    assert_eq!(desk.titles(), ["Connected", "hello"]);
    let label = desk.label(("event", 1_usize));
    assert!(label.starts_with("Received, hello, 5 bytes, "), "{label}");
    assert_eq!(desk.message().as_deref(), Some("hello"), "the last event");
    desk.click(("event", 0_usize));
    assert_eq!(desk.label("event-title"), "Connected");
    desk.start(|_, _| remote.message("next"));
    desk.wait(DELAY);
    assert_eq!(
        desk.label("event-title"),
        "Connected",
        "the selection stays"
    );
    desk.press("down");
    assert_eq!(desk.message().as_deref(), Some("hello"));
    desk.press("escape");
    assert_eq!(desk.message().as_deref(), Some("next"));
}

#[gpui_kit::test]
fn the_values_stay_while_the_tool_is_active(cx: &mut TestAppContext) {
    let (mut desk, _remote) = Desk::connected(cx);
    let before = desk.input();
    assert!(!desk.has("url-field") && desk.has("session-values"));
    desk.press("shift-cmd-backspace");
    desk.press("ctrl-tab");
    let other = Input::new("raw").with("url", "chat://example.org");
    desk.shell(|shell, window, cx| shell.open_tool("chat", Some(other), window, cx));
    assert_eq!(desk.input(), before);
    desk.press("cmd-.");
    assert_eq!(desk.phase(), Phase::Idle);
    assert!(desk.has("url-field"));
    desk.press("shift-cmd-backspace");
    assert_eq!(desk.input().text("url"), "");
}

#[gpui_kit::test]
fn the_list_follows_the_events_only_at_its_end(cx: &mut TestAppContext) {
    let (mut desk, remote) = Desk::connected(cx);
    desk.send_many(&remote, 100);
    assert!(desk.has(("event", 100_usize)), "the last row is visible");
    desk.act(|window, cx| {
        let up = ScrollDelta::Pixels(point(px(0.), px(WHEEL)));
        window.scroll("events", up, cx);
    });
    assert!(!desk.has(("event", 100_usize)));
    let top = desk.start(|window, _| window.find(("event", 85_usize)).bounds().top());
    desk.send_many(&remote, 12);
    assert_eq!(desk.unseen(), 12);
    let still = desk.start(|window, _| window.find(("event", 85_usize)).bounds().top());
    assert_eq!(top, still, "the rows do not move");
    desk.click("new-events");
    assert!(desk.has(("event", 112_usize)));
    assert_eq!(desk.unseen(), 0);
    assert!(!desk.has("new-events"));
}

#[gpui_kit::test]
fn the_oldest_events_disappear(cx: &mut TestAppContext) {
    let (mut desk, remote) = Desk::connected(cx);
    desk.send_many(&remote, LIMIT + 4);
    assert_eq!(desk.titles().len(), LIMIT);
    assert_eq!(desk.label("removed-events"), "Removed 5 old events");
    assert_eq!(
        desk.titles().last().unwrap(),
        &format!("message {}", LIMIT + 3)
    );
    desk.click("clear-events");
    assert!(desk.titles().is_empty());
    assert!(!desk.has("removed-events"));
    assert_eq!(desk.phase(), Phase::Active);
}

#[gpui_kit::test]
fn the_filter_and_the_copy_use_the_same_events(cx: &mut TestAppContext) {
    let (mut desk, remote) = Desk::connected(cx);
    desk.send_many(&remote, 12);
    desk.click("event-filter");
    desk.type_text("MESSAGE 1");
    assert_eq!(desk.titles(), ["message 1", "message 10", "message 11"]);
    desk.click("copy-events");
    let text = desk.cx.update(|cx| cx.read_from_clipboard()).unwrap();
    let text = text.text().unwrap();
    assert_eq!(text.lines().count(), 3);
    assert!(
        text.lines()
            .all(|line| line.contains("\tReceived\tmessage 1"))
    );
}

#[gpui_kit::test]
fn the_user_sends_texts(cx: &mut TestAppContext) {
    let (mut desk, remote) = Desk::connected(cx);
    // The field has the focus after the start.
    desk.press("cmd-enter");
    assert!(remote.sent().is_empty(), "an empty text cannot leave");
    for text in ["one", "two"] {
        desk.type_text(text);
        desk.press("cmd-enter");
        assert_eq!(desk.draft(), "");
    }
    assert_eq!(remote.sent(), ["one", "two"]);
    desk.type_text("fail");
    desk.click("send");
    assert_eq!(desk.draft(), "fail", "the text stays");
    assert!(
        desk.alert("send-problem")
            .unwrap()
            .starts_with("The text did not reach")
    );
    desk.act(|window, cx| {
        window.press("cmd-a", cx);
        window.press("backspace", cx);
    });
    desk.type_text("new");
    desk.press("up");
    assert_eq!(desk.draft(), "two");
    desk.press("up");
    assert_eq!(desk.draft(), "one");
    desk.press("cmd-enter");
    assert!(!desk.has("send-problem"));
    assert_eq!(remote.sent(), ["one", "two", "one"]);
    desk.press("up");
    desk.press("down");
    assert_eq!(desk.draft(), "");
}

#[gpui_kit::test]
fn the_message_field_gets_the_focus_after_a_start_with_the_keyboard(cx: &mut TestAppContext) {
    let (mut desk, _remote) = Desk::chat(cx);
    desk.fill("url", "chat://example.com");
    desk.tab_to("Connect");
    desk.press("enter");
    assert_eq!(desk.phase(), Phase::Active);
    desk.type_text("hello");
    assert_eq!(desk.draft(), "hello");
}

#[gpui_kit::test]
fn an_earlier_key_on_a_button_does_not_affect_the_next_focus(cx: &mut TestAppContext) {
    for (is_in_list, is_click) in [(true, false), (false, false), (false, true)] {
        let (mut desk, _remote) = Desk::chat(cx);
        let held = desk.cx.update(Held::install);
        desk.fill("url", "chat://example.com");
        if is_in_list {
            desk.press("alt-cmd-f");
            desk.press("enter");
        } else {
            desk.tab_to("Connect again");
            desk.press("space");
        }
        // The next key or the click removes the fields.
        if is_click {
            desk.click("start-session");
        } else {
            desk.press("cmd-enter");
        }
        assert_eq!(desk.phase(), Phase::Starting(true));
        let window = desk.cx.update(|cx| desk.shell.focus_handle(cx));
        let focus = desk.start(|window, cx| window.focused(cx));
        let has_moved = focus.is_some_and(|focus| focus != window);
        assert!(has_moved, "{is_in_list} {is_click}");
        assert!(held.run_next());
        desk.cx.update(|cx| cx.remove_global::<Held>());
    }
}

#[gpui_kit::test]
fn a_held_run_key_starts_the_tool_and_sends_no_earlier_draft(cx: &mut TestAppContext) {
    let (mut desk, remote) = Desk::connected(cx);
    desk.type_text("draft");
    desk.press("cmd-.");
    desk.press_down("cmd-enter", false);
    desk.repeat("cmd-enter");
    assert_eq!(desk.phase(), Phase::Active);
    assert_eq!(desk.draft(), "draft");
    assert!(remote.sent().is_empty());
    desk.press_down("cmd-enter", false);
    desk.repeat("cmd-enter");
    assert_eq!(remote.sent(), ["draft"]);
}

#[gpui_kit::test]
fn a_late_start_leaves_the_focus_in_a_dialog_and_in_another_tool(cx: &mut TestAppContext) {
    for is_dialog in [true, false] {
        let (mut desk, _remote) = Desk::chat(cx);
        let held = desk.cx.update(Held::install);
        desk.fill("url", "chat://example.com");
        desk.press("cmd-enter");
        if is_dialog {
            desk.act(|window, cx| window.dispatch_action(Box::new(kogu::actions::About), cx));
        } else {
            // The tool has no field for a text.
            desk.open("copies");
        }
        let before = desk.start(|window, cx| window.focused(cx));
        assert!(held.run_next());
        desk.wait(DELAY);
        assert_eq!(desk.start(|window, cx| window.focused(cx)), before);
        desk.cx.update(|cx| cx.remove_global::<Held>());
    }
}

#[gpui_kit::test]
fn an_event_after_the_end_disappears(cx: &mut TestAppContext) {
    let (mut desk, remote) = Desk::connected(cx);
    desk.click("stop-session");
    assert_eq!(desk.phase(), Phase::Idle);
    assert_eq!(remote.counts(), (1, 1));
    assert_eq!(desk.state(), "Stopped");
    assert!(desk.has("start-session") && !desk.has("composer"));
    desk.start(|_, _| remote.message("late"));
    desk.wait(DELAY);
    assert_eq!(desk.titles(), ["Connected"]);
    // The earlier events stay for the next connection.
    desk.click("start-session");
    assert_eq!(desk.titles(), ["Connected", "Connected"]);
    assert_eq!(remote.counts(), (2, 1));
}

#[gpui_kit::test]
fn the_view_notices_the_end_of_the_connection(cx: &mut TestAppContext) {
    let (mut desk, remote) = Desk::connected(cx);
    desk.start(|_, _| remote.end());
    desk.wait(DELAY);
    assert_eq!(desk.phase(), Phase::Idle);
    assert_eq!(desk.state(), "The server closed the connection");
    assert_eq!(remote.counts(), (1, 1));
    let event = Event::new(Direction::Failed, "late");
    desk.start(|_, _| remote.event(event));
    desk.wait(DELAY);
    assert_eq!(desk.titles().len(), 2);
}

#[gpui_kit::test]
fn the_connection_continues_behind_another_tool(cx: &mut TestAppContext) {
    let (mut desk, remote) = Desk::connected(cx);
    let has_mark =
        |desk: &mut Desk| desk.start(|window, _| window.try_find_by_label("Active").is_some());
    assert!(has_mark(&mut desk));
    desk.open("letters");
    desk.start(|_, _| remote.message("behind"));
    desk.wait(DELAY);
    assert!(has_mark(&mut desk));
    desk.open("chat");
    assert_eq!(desk.titles(), ["Connected", "behind"]);
    desk.press("cmd-.");
    assert!(!has_mark(&mut desk));
}

#[gpui_kit::test]
fn a_failed_start_explains_the_next_step(cx: &mut TestAppContext) {
    let (mut desk, _remote) = Desk::chat(cx);
    desk.click("start-session");
    assert_eq!(desk.phase(), Phase::Idle);
    assert!(desk.has("url-problem"), "the URL is empty");
    desk.fill("url", "closed");
    desk.press("cmd-enter");
    let expected = "The server refuses the connection.\nCheck the port of the URL.";
    assert_eq!(desk.alert("session-problem").as_deref(), Some(expected));
    assert!(desk.has("start-session"));
    desk.fill("url", "wrong");
    desk.press("cmd-enter");
    assert!(desk.has("url-problem") && !desk.has("session-problem"));
    desk.fill("url", "panic");
    desk.press("cmd-enter");
    assert!(
        desk.alert("session-problem")
            .unwrap()
            .starts_with("Chat failed because")
    );
    desk.press("shift-cmd-backspace");
    assert!(!desk.has("session-problem"));
}

#[gpui_kit::test]
fn a_slow_start_and_a_slow_end_are_visible(cx: &mut TestAppContext) {
    let (mut desk, remote) = Desk::chat(cx);
    let held = desk.cx.update(Held::install);
    desk.change("url", "chat://example.com");
    desk.start(|window, cx| window.press("cmd-enter", cx));
    assert_eq!(desk.phase(), Phase::Starting(false));
    assert!(desk.has("url-field"));
    desk.wait(DELAY);
    assert_eq!(desk.phase(), Phase::Starting(true));
    assert_eq!(desk.state(), "Starting…");
    // The start ends before the tool runs.
    desk.press("cmd-.");
    assert!(held.run_next());
    desk.wait(DELAY);
    assert_eq!(desk.phase(), Phase::Idle);
    assert_eq!(remote.counts(), (0, 0));

    desk.press("cmd-enter");
    assert!(held.run_next());
    desk.wait(DELAY);
    assert_eq!(desk.phase(), Phase::Active);
    desk.start(|window, cx| window.press("cmd-.", cx));
    assert_eq!(desk.phase(), Phase::Stopping(false));
    desk.wait(SLOW_STOP);
    assert_eq!(desk.state(), "Stopping…");
    assert!(held.run_next());
    desk.wait(DELAY);
    assert_eq!(desk.phase(), Phase::Idle);
    assert_eq!(remote.counts(), (1, 1));
}

#[gpui_kit::test]
fn the_end_of_the_app_stops_the_tool(cx: &mut TestAppContext) {
    let (mut desk, remote) = Desk::connected(cx);
    desk.shell(|shell, window, cx| assert!(shell.can_quit(window, cx), "there is no question"));
    let window = desk.window;
    desk.shell = {
        // The window owns the last handle.
        let other = desk
            .cx
            .add_window(|window, cx| Shell::new(Catalog::new(Vec::new()), window, cx));
        other.root(desk.cx).unwrap()
    };
    desk.cx
        .update_window(window, |_, window, _| window.remove_window())
        .unwrap();
    desk.cx.run_until_parked();
    assert_eq!(remote.counts(), (1, 1));
}

#[gpui_kit::test]
fn a_narrow_window_shows_the_content_below_the_list(cx: &mut TestAppContext) {
    let (mut desk, _remote) = Desk::connected(cx);
    let places = |desk: &mut Desk| {
        desk.start(|window, _| {
            let of = |id| window.find(id).bounds();
            (of("events"), of("event-title"))
        })
    };
    let (list, title) = places(&mut desk);
    assert!(list.right() <= title.left());
    desk.cx
        .simulate_window_resize(desk.window, gpui_kit::size(px(600.), px(780.)));
    desk.act(|_, _| {});
    desk.act(|_, _| {});
    let (list, title) = places(&mut desk);
    assert!(list.bottom() <= title.top());
}
