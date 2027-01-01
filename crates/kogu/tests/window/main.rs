//! Operates the window like a user, with invented tools and with all tools of the app.

#[path = "../../examples/sessions/tools.rs"]
mod sessions;
#[path = "../../examples/shell/tools.rs"]
mod tools;

mod dialogs;
mod earlier;
mod find;
mod held_keys;
mod hex;
mod hex_jobs;
mod list;
mod page;
mod palette;
mod quit;
mod real;
mod runner;
mod session;
mod start;
mod trail;
mod trash;
mod voiceover;

use std::time::Duration;

use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Context, ElementId, Entity, TestAppContext, Window,
    base::Root,
    component::WindowExt as _,
    test::{TestQueryExt as _, TestWindowExt as _},
};
use kogu::{
    actions,
    catalog::Catalog,
    settings::{Appearance, Settings, Values},
    ui::{
        Page, Shell,
        page::{Outcome, trash::Trash},
    },
};
use kogu_form::FormEvent;
use kogu_tool::{Input, Tool, Value};

/// Longer than every delay of the window.
const DELAY: Duration = Duration::from_secs(1);

/// The window with the tools.
struct Desk<'a> {
    cx: &'a mut TestAppContext,
    window: AnyWindowHandle,
    shell: Entity<Shell>,
}

impl<'a> Desk<'a> {
    /// Opens the window with the invented tools.
    fn new(cx: &'a mut TestAppContext) -> Self {
        Self::with(tools::all(), Values::default(), cx)
    }

    fn with(tools: Vec<Box<dyn Tool>>, values: Values, cx: &'a mut TestAppContext) -> Self {
        let mut shell = None;
        cx.update(|cx| {
            gpui_kit::init(cx);
            kogu_ui::theme::init(cx);
            Settings::temporary(values, cx);
            actions::init(cx);
            cx.set_global(Trash::new(|_| Err("The tests have no Trash.".to_owned())));
        });
        let window = cx.add_window(|window, cx| {
            let view = cx.new(|cx| Shell::new(Catalog::new(tools), window, cx));
            shell = Some(view.clone());
            Root::new(view, window, cx)
        });
        let mut desk = Self {
            window: window.into(),
            shell: shell.unwrap(),
            cx,
        };
        desk.act(|_, _| {});
        desk
    }

    /// Draws the window, performs a step, and waits for its results.
    fn act<R>(&mut self, act: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        let result = self.start(act);
        self.wait(DELAY);
        result
    }

    /// Draws the window, and performs a step. No time passes.
    fn start<R>(&mut self, act: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        let result = self.cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            act(window, cx)
        });
        self.cx.run_until_parked();
        result.unwrap()
    }

    fn wait(&mut self, time: Duration) {
        self.cx.executor().advance_clock(time);
        self.cx.run_until_parked();
    }

    fn press(&mut self, key: &str) {
        self.act(|window, cx| window.press(key, cx));
    }

    /// Types a text at the focus.
    fn write(&mut self, text: &str) {
        self.act(|window, cx| window.input(text, cx));
    }

    /// Presses Tab until the element with a label has the focus.
    fn tab_to(&mut self, label: &str) {
        for _ in 0..40 {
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

    /// Presses Tab until the element with an ID has the focus.
    fn tab_to_id(&mut self, id: &'static str) {
        for _ in 0..40 {
            self.press("tab");
            if self.start(|window, _| window.find(id).focused()) == Some(true) {
                return;
            }
        }
        panic!("Tab does not reach {id}");
    }

    fn click(&mut self, id: impl Into<ElementId>) {
        self.act(|window, cx| window.click(id, cx));
    }

    fn has(&mut self, id: impl Into<ElementId>) -> bool {
        self.start(|window, _| window.try_find(id).is_some())
    }

    /// Returns the text of the alert with an ID.
    fn alert(&mut self, id: impl Into<ElementId>) -> Option<String> {
        let id = id.into();
        let texts = self.start(|window, _| gpui_kit::base::test_support::texts(window));
        let text = texts.iter().find(|text| text.path().last() == Some(&id));
        text.map(|text| text.text().to_owned())
    }

    fn has_dialog(&mut self) -> bool {
        self.start(|window, cx| window.has_active_dialog(cx))
    }

    /// Returns the number of the messages in the corner of the window.
    fn notices(&mut self) -> usize {
        self.start(|window, cx| window.notifications(cx).len())
    }

    fn shell(&mut self, act: impl FnOnce(&mut Shell, &mut Window, &mut Context<Shell>)) {
        let shell = self.shell.clone();
        self.act(|window, cx| shell.update(cx, |shell, cx| act(shell, window, cx)));
    }

    fn open(&mut self, tool: &str) {
        self.shell(|shell, window, cx| shell.open_tool(tool, None, window, cx));
    }

    fn page(&mut self) -> Entity<Page> {
        self.cx
            .update(|cx| self.shell.read(cx).page().cloned())
            .expect("the window shows a tool")
    }

    /// Returns the identifier of the tool in the window.
    fn tool(&mut self) -> Option<&'static str> {
        self.cx.update(|cx| {
            let page = self.shell.read(cx).page()?;
            Some(page.read(cx).tool().info().id)
        })
    }

    /// Changes a value of the form, and lets the form send its event. No time passes.
    fn change(&mut self, field: &'static str, value: impl Into<Value>) {
        let (page, value) = (self.page(), value.into());
        self.start(|window, cx| {
            let form = page.read(cx).form().clone();
            form.update(cx, |form, cx| {
                let mut input = form.input(cx);
                input.set(field, value);
                form.show(form.fields().to_vec(), input, window, cx);
                cx.emit(FormEvent::Changed);
            });
        });
    }

    /// Changes a value of the form, and waits for the result.
    fn fill(&mut self, field: &'static str, value: impl Into<Value>) {
        self.change(field, value);
        self.wait(DELAY);
    }

    fn input(&mut self) -> Input {
        let page = self.page();
        self.cx.update(|cx| page.read(cx).input(cx))
    }

    fn outcome(&mut self) -> Outcome {
        let page = self.page();
        self.cx.update(|cx| page.read(cx).outcome().clone())
    }

    /// Returns the first text of the result.
    fn text(&mut self) -> Option<String> {
        self.result(|report| report.first_text().to_owned())
    }

    /// Returns a value of the result.
    fn fact(&mut self, name: &str) -> Option<String> {
        self.result(|report| report.fact(name).map(str::to_owned))?
    }

    fn result<R>(&mut self, read: impl FnOnce(&kogu_tool::Report) -> R) -> Option<R> {
        let page = self.page();
        self.cx.update(|cx| {
            let view = page.read(cx).report().read(cx);
            view.report().map(|report| read(report))
        })
    }

    fn settings(&mut self) -> Values {
        self.cx.update(|cx| Settings::get(cx).clone())
    }
}
