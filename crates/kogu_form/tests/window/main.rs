//! Operates the fields like a user, with invented tools.

mod options;
mod pairs;
mod paths;
mod problems;
mod small;
mod texts;

use std::{cell::RefCell, path::PathBuf, rc::Rc, time::Duration};

use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Context, ElementId, Entity, ExternalPaths,
    FileDropEvent, InteractiveElement as _, IntoElement, ParentElement as _, PlatformInput, Render,
    Styled as _, TestAppContext, Window,
    base::{Root, TestSupportExt as _},
    component::{WindowExt as _, input::AnyInputState, v_flex},
    div,
    test::TestWindowExt as _,
};
use kogu_form::{Arrangement, Form, FormEvent, Inputs, Options};
use kogu_tool::{Field, Input, Kind, Value};
use kogu_ui::theme;

/// Longer than every delay of the window.
const DELAY: Duration = Duration::from_secs(1);

/// Returns the fields of an invented tool, as `Tool::fields` does.
type Fields = fn(&Input) -> Vec<Field>;

/// Shows both halves of the form.
struct Page {
    form: Entity<Form>,
    options: Entity<Options>,
    inputs: Entity<Inputs>,
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // A page without a large field shows its result below the inputs.
        let is_small = |field: &Field| matches!(field.kind, Kind::Line | Kind::Pairs { .. });
        let is_short = self.form.read(cx).fields().iter().all(is_small);
        let inputs = div().w_full().child(self.inputs.clone());
        v_flex()
            .size_full()
            .child(self.options.clone())
            .child(if is_short {
                inputs.flex_none()
            } else {
                inputs.flex_1().min_h_0()
            })
            .child(div().id("result").test_support())
    }
}

/// The window with the fields of a tool. It shows the fields again after each change, as
/// the page of a tool does.
struct Desk<'a> {
    cx: &'a mut TestAppContext,
    window: AnyWindowHandle,
    form: Entity<Form>,
    inputs: Entity<Inputs>,
    fields: Fields,
    events: Rc<RefCell<Vec<FormEvent>>>,
}

impl<'a> Desk<'a> {
    fn new(fields: Fields, cx: &'a mut TestAppContext) -> Self {
        Self::with_input(fields, Input::default(), cx)
    }

    fn with_input(fields: Fields, input: Input, cx: &'a mut TestAppContext) -> Self {
        cx.executor().allow_parking();
        cx.update(|cx| {
            gpui_kit::init(cx);
            theme::init(cx);
        });
        let events = Rc::new(RefCell::new(Vec::new()));
        let mut parts = None;
        let window = cx.add_window(|window, cx| {
            let form = cx.new(|cx| Form::new(window, cx));
            let options = cx.new(|cx| Options::new(form.clone(), cx));
            let inputs = cx.new(|cx| Inputs::new(form.clone(), cx));
            let log = events.clone();
            cx.subscribe_in(
                &form,
                window,
                move |_: &mut Root, form, event, window, cx| {
                    log.borrow_mut().push(*event);
                    if *event == FormEvent::Changed {
                        form.update(cx, |form, cx| {
                            let input = form.input(cx);
                            form.show(fields(&input), input, window, cx);
                        });
                    }
                },
            )
            .detach();
            let page_form = form.clone();
            parts = Some((form, inputs.clone()));
            let page = cx.new(|_| Page {
                form: page_form,
                options,
                inputs,
            });
            // Only an active window tells its elements about the focus.
            window.activate_window();
            Root::new(page, window, cx)
        });
        let (form, inputs) = parts.unwrap();
        let mut desk = Self {
            cx,
            window: window.into(),
            form,
            inputs,
            fields,
            events,
        };
        desk.show(input);
        desk
    }

    /// Shows other values, as the page does after the user opens an example.
    fn show(&mut self, input: Input) {
        let fields = (self.fields)(&input);
        self.form(|form, window, cx| form.show(fields, input, window, cx));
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

    fn form<R>(&mut self, act: impl FnOnce(&mut Form, &mut Window, &mut Context<Form>) -> R) -> R {
        let form = self.form.clone();
        self.act(|window, cx| form.update(cx, |form, cx| act(form, window, cx)))
    }

    fn press(&mut self, keys: &str) {
        for key in keys.split(' ') {
            self.act(|window, cx| window.press(key, cx));
        }
    }

    fn write(&mut self, text: &str) {
        self.act(|window, cx| window.input(text, cx));
    }

    fn click(&mut self, id: impl Into<ElementId>) {
        self.act(|window, cx| window.click(id, cx));
    }

    /// Returns whether the window shows an element.
    fn has(&mut self, id: impl Into<ElementId>) -> bool {
        self.act(|window, _| window.try_find(id).is_some_and(|element| element.visible()))
    }

    /// Drops files on an element.
    fn drop_on(&mut self, id: impl Into<ElementId>, paths: &[PathBuf]) {
        let paths = ExternalPaths(paths.iter().cloned().collect());
        let position = self.act(|window, cx| {
            let position = window.find(id).bounds().center();
            let enter = FileDropEvent::Entered { position, paths };
            window.dispatch_event(PlatformInput::FileDrop(enter), cx);
            position
        });
        self.act(|window, cx| {
            let submit = FileDropEvent::Submit { position };
            window.dispatch_event(PlatformInput::FileDrop(submit), cx);
        });
    }

    fn focus(&mut self, field: &str) {
        self.form(|form, window, cx| form.go_to(field, None, window, cx));
    }

    fn arrange(&mut self, arrangement: Arrangement) {
        let inputs = self.inputs.clone();
        self.act(|_, cx| inputs.update(cx, |inputs, cx| inputs.set_arrangement(arrangement, cx)));
    }

    fn input(&mut self) -> Input {
        self.cx.update(|cx| self.form.read(cx).input(cx))
    }

    fn text(&mut self, id: &str) -> String {
        self.input().text(id).to_owned()
    }

    fn value(&mut self, id: &str) -> Option<Value> {
        self.input().value(id).cloned()
    }

    /// Returns the text and the selection of the editor with the focus.
    fn editor(&mut self) -> (String, std::ops::Range<usize>) {
        self.act(|window, cx| {
            let input = window
                .focused_input(cx)
                .expect("an editor has the focus")
                .clone();
            let selection = match &input {
                AnyInputState::Input(state) => state.read(cx).selected_range(),
                AnyInputState::Editor(state) => state.read(cx).selected_range(),
                _ => panic!("the form has no other editors"),
            };
            (input.value(cx).to_string(), selection)
        })
    }

    fn clipboard(&mut self) -> Option<String> {
        self.cx.read_from_clipboard()?.text()
    }

    /// Returns the events since the previous call.
    fn events(&mut self) -> Vec<FormEvent> {
        self.events.take()
    }

    /// Returns the number of notices, and closes them.
    fn notices(&mut self) -> usize {
        self.act(|window, cx| {
            let count = window.notifications(cx).len();
            window.clear_notifications(cx);
            count
        })
    }
}
