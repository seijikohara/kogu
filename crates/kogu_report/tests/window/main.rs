//! Operates the view of a result like a user.

mod bytes;
mod diff;
mod facts;
mod files;
mod find;
mod layout;
mod markdown;
mod marks;
mod parts;
mod picture;
mod table;
mod text;
mod tree;

use std::{
    cell::RefCell,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, ClipboardItem, Context, ElementId, Entity, MouseButton,
    Pixels, Point, ScrollDelta, Subscription, TestAppContext, Window,
    base::Root,
    component::{WindowExt as _, input::EditorState},
    point, px,
    test::{ElementSnapshot, TestEventExt as _, TestQueryExt as _, TestWindowExt as _},
};
use kogu_report::{ReportEvent, ReportView, SecretClipboard};
use kogu_tool::Report;

/// Longer than every delay of the view.
const DELAY: Duration = Duration::from_secs(1);
/// The mark of a secret on the clipboard of a test.
const SECRET_MARK: &str = "secret";
/// The number of scroll steps for the measurement of a drawing.
const STEPS: u32 = 20;
/// The window draws several times for a step of a test.
const DRAWINGS: u32 = 3;
/// A build for tests is much slower than the app.
const SLOW: Duration = Duration::from_millis(100);

/// A window with only the view.
struct Desk<'a> {
    cx: &'a mut TestAppContext,
    window: AnyWindowHandle,
    view: Entity<ReportView>,
    events: Rc<RefCell<Vec<ReportEvent>>>,
    _subscription: Subscription,
}

impl<'a> Desk<'a> {
    fn new(cx: &'a mut TestAppContext) -> Self {
        cx.update(|cx| {
            gpui_kit::init(cx);
            kogu_ui::theme::init(cx);
            cx.set_reduce_motion(true);
            cx.set_global(SecretClipboard::new(|text, cx| {
                let mark = SECRET_MARK.to_owned();
                cx.write_to_clipboard(ClipboardItem::new_string_with_metadata(
                    text.to_owned(),
                    mark,
                ));
                true
            }));
        });
        let mut view = None;
        let window = cx.add_window(|window, cx| {
            let content = cx.new(|cx| ReportView::new(window, cx));
            view = Some(content.clone());
            Root::new(content, window, cx)
        });
        let view = view.unwrap();
        let events = Rc::new(RefCell::new(Vec::new()));
        let subscription = cx.update(|cx| {
            let events = events.clone();
            cx.subscribe(&view, move |_, event: &ReportEvent, _| {
                events.borrow_mut().push(event.clone());
            })
        });
        Self {
            window: window.into(),
            view,
            events,
            _subscription: subscription,
            cx,
        }
    }

    /// Creates a window that shows a report.
    fn with(report: Report, cx: &'a mut TestAppContext) -> Self {
        let mut desk = Self::new(cx);
        desk.show(report);
        desk
    }

    /// Draws the window, performs a step, and waits for its results.
    fn act<R>(&mut self, act: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        let result = self
            .cx
            .update_window(self.window, |_, window, cx| {
                window.render_frame(cx);
                act(window, cx)
            })
            .unwrap();
        self.cx.run_until_parked();
        self.cx.executor().advance_clock(DELAY);
        self.cx.run_until_parked();
        result
    }

    fn view<R>(
        &mut self,
        act: impl FnOnce(&mut ReportView, &mut Window, &mut Context<ReportView>) -> R,
    ) -> R {
        let view = self.view.clone();
        self.act(|window, cx| view.update(cx, |view, cx| act(view, window, cx)))
    }

    fn show(&mut self, report: Report) {
        self.view(|view, window, cx| view.show(Arc::new(report), window, cx));
    }

    fn press(&mut self, key: &str) {
        self.act(|window, cx| window.press(key, cx));
    }

    fn write(&mut self, text: &str) {
        self.act(|window, cx| window.input(text, cx));
    }

    /// Clicks an element in a scope, such as `("section", 0)`.
    fn click(&mut self, scope: (&'static str, usize), id: impl Into<ElementId>) {
        self.act(|window, cx| window.within(scope).click(id, cx));
    }

    /// Clicks a position, for an element without a unique identity.
    fn click_at(&mut self, position: Point<Pixels>) {
        self.act(|window, cx| {
            window.pointer_move(position, None, cx);
            window.pointer_down(position, MouseButton::Left, cx);
            window.pointer_up(position, MouseButton::Left, cx);
        });
    }

    /// Shows a large report, scrolls in an element, and checks the time of a drawing.
    fn scroll_quickly(&mut self, report: Report, id: &'static str) {
        let start = Instant::now();
        self.show(report);
        println!("The first drawing of {id} needed {:?}", start.elapsed());
        let start = Instant::now();
        for _ in 0..STEPS {
            let delta = ScrollDelta::Pixels(point(px(0.), px(-3_000.)));
            self.act(|window, cx| window.scroll(id, delta, cx));
        }
        let time = start.elapsed() / STEPS / DRAWINGS;
        println!("A drawing of {id} needed {time:?}");
        assert!(time < SLOW, "{time:?}");
    }

    fn elements(&mut self) -> Vec<ElementSnapshot> {
        self.act(|window, _| window.elements())
    }

    fn has_label(&mut self, label: &str) -> bool {
        self.act(|window, _| window.try_find_by_label(label).is_some())
    }

    fn section(&mut self, index: usize) -> ElementSnapshot {
        self.act(|window, _| window.find(("section", index)))
    }

    /// Returns all texts that the window draws and gives to VoiceOver.
    fn texts(&mut self) -> Vec<String> {
        let drawn = self.act(|window, _| gpui_kit::base::test_support::texts(window));
        let drawn = drawn.iter().map(|text| text.text().to_owned());
        let elements = self.elements();
        let spoken = elements.iter().flat_map(|element| {
            [element.label(), element.value(), element.description()]
                .into_iter()
                .flatten()
                .map(ToOwned::to_owned)
        });
        drawn.chain(spoken).collect()
    }

    fn has_text(&mut self, text: &str) -> bool {
        self.texts().iter().any(|other| other.contains(text))
    }

    /// Returns the text of the clipboard, and whether it has the mark of a secret.
    fn clipboard(&mut self) -> (String, bool) {
        let item = self
            .cx
            .read_from_clipboard()
            .expect("the clipboard has an item");
        let is_secret = item.metadata().is_some_and(|mark| mark == SECRET_MARK);
        (item.text().unwrap_or_default(), is_secret)
    }

    /// Clicks the editor of the only text, and returns its state.
    fn editor(&mut self) -> Entity<EditorState> {
        let editor = self.act(|window, _| {
            let ids = ["text", "marks"];
            ids.into_iter().find(|id| window.try_find(*id).is_some())
        });
        self.act(|window, cx| window.click(editor.expect("a text is in the window"), cx));
        let input = self.act(|window, cx| window.focused_input(cx));
        let input = input.expect("an input has the focus");
        input.as_editor().expect("the input is an editor").clone()
    }

    /// Returns the number of messages in the corner of the window.
    fn messages(&mut self) -> usize {
        self.act(|window, cx| window.notifications(cx).len())
    }

    fn events(&self) -> Vec<ReportEvent> {
        self.events.borrow().clone()
    }
}
