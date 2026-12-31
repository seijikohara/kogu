//! The window with the title bar, the list of the tools, and the page.

use std::{collections::BTreeMap, time::Duration};

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, ExternalPaths, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render,
    StyleRefinement, Styled as _, Subscription, Task, Window,
    base::cached_unless_a11y,
    component::{
        ActiveTheme as _, WindowExt as _,
        dialog::DialogId,
        resizable::{ResizableState, h_resizable, resizable_panel},
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use kogu_tool::{Clipping, Input};
use kogu_ui::notices;

use super::{
    Page, dialogs, hex,
    page::PageEvent,
    palette::{self, Purpose},
    repeats,
    sidebar::{Sidebar, SidebarEvent},
    start::{self, Start, StartEvent},
    trail::{Step, Trail, TrailEvent},
};
use crate::{
    actions::{
        About, ClearForm, CloseWindow, CopyResult, FillFromClipboard, Find, FindTool, FocusSidebar,
        LargerText, LoadExample, MatchSystem, Minimize, NextMode, PreviousMode, Quit,
        ResetTextSize, RunTool, ShowKeys, ShowSettings, ShowStart, SmallerText, StopTool,
        ToggleFavorite, ToggleSidebar, ToggleWrap, UseDark, UseLight, WINDOW_CONTEXT, Zoom,
    },
    catalog::Catalog,
    settings::{Appearance, Settings, Values},
};

/// The name that GPUI uses to show the area for dropped files.
const DROP_GROUP: &str = "window";
const SIDEBAR_WIDTH: f32 = 232.;
const SIDEBAR_WIDTHS: (f32, f32) = (170., 400.);
const APP_NAME: &str = "Kogu";
/// The longest time that a closed window waits for the end of a save. A longer wait would
/// keep the app open if the volume does not answer. The temporary file can then stay.
pub const SAVE_STOP_LIMIT: Duration = Duration::from_secs(5);
/// The time between two checks whether a save ended.
const SAVE_CHECK: Duration = Duration::from_millis(50);

/// The content of the window.
pub struct Shell {
    focus: FocusHandle,
    /// Whether the last key pressed a button. If the button disappears, a second press must
    /// not change the text of a field, or start the tool.
    pressed_button: bool,
    catalog: Catalog,
    sidebar: Entity<Sidebar>,
    start: Entity<Start>,
    trail: Entity<Trail>,
    /// The pages of the tools that the user opened. They keep the values and the results
    /// until the end of the app.
    pages: BTreeMap<&'static str, Entity<Page>>,
    /// The tool in the window. `None` is the start page.
    selected: Option<&'static str>,
    columns: Entity<ResizableState>,
    /// The tools with changes that are not on the disk, and an explanation of the loss.
    unsaved: BTreeMap<&'static str, String>,
    /// The last question whether the window can close.
    question: Option<DialogId>,
    /// Closes the window after the end of a save. The user already agreed.
    closing: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for Shell {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Shell {
    pub fn new(catalog: Catalog, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Settings::update(cx, |values| values.keep_tools(&catalog));
        let sidebar = cx.new(|cx| Sidebar::new(catalog.clone(), cx));
        let start = cx.new(|cx| Start::new(catalog.clone(), window, cx));
        let trail = cx.new(|cx| Trail::new(catalog.clone(), cx));
        let subscriptions = vec![
            cx.observe_window_appearance(window, |_, _, cx| Settings::apply(cx)),
            cx.observe_global::<Settings>(|_, cx| cx.notify()),
            cx.on_focus_lost(window, |this, window, cx| this.restore_focus(window, cx)),
            cx.subscribe_in(&sidebar, window, |this, _, event, window, cx| {
                let SidebarEvent::Open(id) = *event;
                this.open_tool(id, None, window, cx);
            }),
            cx.subscribe_in(&start, window, |this, _, event, window, cx| {
                match event.clone() {
                    // The user can open another tool before the answer for the value.
                    _ if this.selected.is_some() => {}
                    StartEvent::Open(id, input) => this.open_tool(id, input, window, cx),
                    StartEvent::Choose(clipping) => this.use_value(clipping, window, cx),
                }
            }),
            cx.subscribe_in(&trail, window, |this, _, event, window, cx| {
                let (TrailEvent(position), now) = (*event, this.step(cx));
                let step = this
                    .trail
                    .update(cx, |trail, cx| trail.select(position, now, cx));
                if let Some(step) = step {
                    this.open_tool(step.tool, Some(step.input), window, cx);
                }
            }),
        ];
        let shell = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            shell
                .update(cx, |shell, cx| shell.can_close(window, cx))
                .unwrap_or(true)
        });
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        start.update(cx, |start, cx| start.focus(window, cx));
        Self {
            focus,
            pressed_button: false,
            catalog,
            sidebar,
            start,
            trail,
            pages: BTreeMap::new(),
            selected: None,
            columns: cx.new(|_| ResizableState::default()),
            unsaved: BTreeMap::new(),
            question: None,
            closing: None,
            _subscriptions: subscriptions,
        }
    }

    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    pub fn sidebar(&self) -> &Entity<Sidebar> {
        &self.sidebar
    }

    pub fn start(&self) -> &Entity<Start> {
        &self.start
    }

    pub fn trail(&self) -> &Entity<Trail> {
        &self.trail
    }

    /// Returns the page of the tool in the window. The start page is `None`.
    pub fn page(&self) -> Option<&Entity<Page>> {
        self.pages.get(self.selected?)
    }

    /// Shows a tool. With an input, the tool runs for it. Otherwise the page still has its
    /// earlier values and its earlier result.
    pub fn open_tool(
        &mut self,
        id: &str,
        input: Option<Input>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tool) = self.catalog.find(id).cloned() else {
            return;
        };
        let info = tool.info();
        let page = self.pages.get(info.id).cloned().unwrap_or_else(|| {
            let page = cx.new(|cx| Page::new(tool, window, cx));
            // The title bar and the sidebar show the state of the page.
            cx.observe(&page, |this, page, cx| {
                let (id, activity) = {
                    let page = page.read(cx);
                    (page.tool().info().id, page.activity(cx))
                };
                this.sidebar
                    .update(cx, |sidebar, cx| sidebar.set_activity(id, activity, cx));
                cx.notify();
            })
            .detach();
            cx.subscribe_in(&page, window, |this, _, event, window, cx| match event {
                PageEvent::Use(clipping) => this.use_value(clipping.clone(), window, cx),
                PageEvent::Unsaved(loss) => this.set_unsaved(info.id, loss.clone()),
            })
            .detach();
            self.pages.insert(info.id, page.clone());
            page
        });
        if let Some(input) = input {
            page.update(cx, |page, cx| page.load(input, window, cx));
        }
        self.selected = Some(info.id);
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.mark(Some(info.id), cx));
        self.trail
            .update(cx, |trail, cx| trail.show(self.selected, cx));
        Settings::update(cx, |values| values.remember(info.id));
        window.set_window_title(&format!("{} – {APP_NAME}", info.name));
        self.focus_content(window, cx);
        cx.notify();
    }

    /// Moves the keyboard focus to the first field of the tool or of the start page.
    fn focus_content(&self, window: &mut Window, cx: &mut Context<Self>) {
        // The commands need a focus in the window if the tool has no field for a text.
        self.focus.focus(window, cx);
        if let Some(page) = self.page() {
            page.update(cx, |page, cx| page.focus(window, cx));
        } else {
            self.start.update(cx, |start, cx| start.focus(window, cx));
        }
    }

    /// Selects a new focus after the element with the focus disappeared. A mode can have
    /// other fields, and a button can disappear after a click.
    fn restore_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        if !window.has_active_dialog(cx) {
            if self.pressed_button {
                self.focus.focus(window, cx);
            } else {
                self.focus_content(window, cx);
            }
        } else if let Some(focus) = window.focus_lost_restore_target(cx) {
            focus.focus(window, cx);
        }
    }

    /// Returns the tool in the window with its present values.
    fn step(&self, cx: &App) -> Option<Step> {
        let page = self.page()?.read(cx);
        Some(Step {
            tool: page.tool().info().id,
            input: page.input(cx),
        })
    }

    /// Opens a tool with a value from the present tool, and adds both to the trail. The step
    /// of the present tool gets the input that led to the value.
    pub fn connect_tool(
        &mut self,
        id: &'static str,
        input: Input,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(page) = self.page().map(|page| page.read(cx)) {
            let from = Step {
                tool: page.tool().info().id,
                input: page.shown_input(cx),
            };
            let to = Step {
                tool: id,
                input: input.clone(),
            };
            self.trail
                .update(cx, |trail, cx| trail.connect(from, to, cx));
        }
        self.open_tool(id, Some(input), window, cx);
    }

    /// Shows the page for a value without a tool.
    pub fn show_start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = None;
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.mark(None, cx));
        self.trail.update(cx, |trail, cx| trail.show(None, cx));
        window.set_window_title(APP_NAME);
        self.focus_content(window, cx);
        cx.notify();
    }

    /// Shows the tools for a value from outside the window: a dropped file, a file from
    /// the Finder, or the service "Open in Kogu".
    pub fn receive(&mut self, clipping: Clipping, window: &mut Window, cx: &mut Context<Self>) {
        self.start
            .update(cx, |start, cx| start.show(clipping, window, cx));
        self.show_start(window, cx);
    }

    /// Shows the tools for the content of the clipboard.
    fn fill_from_clipboard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let item = cx.read_from_clipboard();
        if let Some(clipping) = item.and_then(|item| start::from_item(&item)) {
            self.receive(clipping, window, cx);
        } else {
            let message = "Copy a text, a file, or an image first.";
            notices::inform("The clipboard has no value", message, window, cx);
        }
    }

    /// Asks for the tool that gets a part of a result.
    pub fn use_value(&mut self, clipping: Clipping, window: &mut Window, cx: &mut Context<Self>) {
        palette::open(Purpose::Use(clipping), self, window, cx);
    }

    /// Tells the window that a tool has changes that are not on the disk. The window asks
    /// before it closes. `loss` explains what the user loses, as a sentence, and `None`
    /// means that all changes are on the disk.
    pub fn set_unsaved(&mut self, tool: &'static str, loss: Option<String>) {
        match loss {
            Some(loss) => self.unsaved.insert(tool, loss),
            None => self.unsaved.remove(tool),
        };
    }

    /// Returns whether the window has no unsaved changes. Otherwise it asks the user, and
    /// closes after the confirmation.
    fn can_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.closing.is_some() {
            return false;
        }
        if self.unsaved.is_empty() {
            return true;
        }
        // The user can repeat the request while the question is open.
        let is_asking = self.question.is_some() && window.active_dialog(cx) == self.question;
        if !is_asking {
            let losses: Vec<&str> = self.unsaved.values().map(String::as_str).collect();
            let shell = cx.weak_entity();
            let close = move |window: &mut Window, cx: &mut App| {
                let _ = shell.update(cx, |shell, cx| shell.close_after_save(window, cx));
            };
            let title = if self.is_saving(cx) {
                "Close Kogu and stop the save?"
            } else {
                "Close Kogu and discard the changes?"
            };
            let id = dialogs::confirm(title, "Close", losses.join(" "), close, window, cx);
            self.question = Some(id);
        }
        false
    }

    fn is_saving(&self, cx: &App) -> bool {
        self.pages.values().any(|page| page.read(cx).is_saving(cx))
    }

    /// Stops a save, and closes the window after its end. The end removes the temporary file
    /// of the save.
    fn close_after_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for page in self.pages.values() {
            if page.read(cx).is_saving(cx) {
                page.update(cx, |page, cx| page.stop(window, cx));
            }
        }
        if !self.is_saving(cx) {
            self.discard_and_close(window);
            return;
        }
        let end = cx.background_executor().now() + SAVE_STOP_LIMIT;
        self.closing = Some(cx.spawn_in(window, async move |this, cx| {
            while this
                .update(cx, |this, cx| this.is_saving(cx))
                .unwrap_or(false)
            {
                if cx.background_executor().now() >= end {
                    log::warn!("a save did not stop before the window closed");
                    break;
                }
                cx.background_executor().timer(SAVE_CHECK).await;
            }
            let _ = this.update_in(cx, |this, window, _| this.discard_and_close(window));
        }));
    }

    fn discard_and_close(&mut self, window: &mut Window) {
        // The end of the app asks the window again.
        self.unsaved.clear();
        self.closing = None;
        window.remove_window();
    }

    /// Returns whether the app can quit now. Otherwise the window asks the user.
    pub fn can_quit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let can_quit = self.can_close(window, cx);
        if !can_quit {
            // The request can come from the Dock while another app is active.
            cx.activate(true);
            window.activate_window();
        }
        can_quit
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.can_close(window, cx) {
            window.remove_window();
        }
    }

    fn render_content(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let page = match self.page() {
            Some(page) => page.clone().into_any_element(),
            None => self.start.clone().into_any_element(),
        };
        let page = v_flex()
            .size_full()
            .min_w_0()
            .bg(cx.theme().background)
            .child(div().flex_1().min_h_0().child(page))
            .child(div().flex_none().child(self.trail.clone()));
        if Settings::get(cx).hides_sidebar {
            return page.into_any_element();
        }
        // The list has many rows, and most changes of the window leave it as it is.
        let style = StyleRefinement::default().size_full();
        let sidebar = cached_unless_a11y(self.sidebar.clone().into(), style, window);
        h_resizable("columns")
            .with_state(&self.columns)
            .child(
                resizable_panel()
                    .size(px(SIDEBAR_WIDTH))
                    .size_range(px(SIDEBAR_WIDTHS.0)..px(SIDEBAR_WIDTHS.1))
                    .fixed()
                    .child(sidebar),
            )
            .child(resizable_panel().child(page))
            .into_any_element()
    }

    /// Adds the commands that work in every state of the window.
    fn add_app_commands<E: gpui_kit::InteractiveElement>(element: E, cx: &mut Context<Self>) -> E {
        let look = |appearance: Appearance| {
            move |cx: &mut App| Settings::update(cx, |values| values.appearance = appearance)
        };
        let (system, light, dark) = (
            look(Appearance::System),
            look(Appearance::Light),
            look(Appearance::Dark),
        );
        element
            .on_action(cx.listener(|this, _: &Quit, window, cx| this.close(window, cx)))
            .on_action(cx.listener(|this, _: &CloseWindow, window, cx| this.close(window, cx)))
            .on_action(|_: &About, window, cx| dialogs::about::open(window, cx))
            .on_action(|_: &ShowSettings, window, cx| dialogs::settings::open(window, cx))
            .on_action(|_: &ShowKeys, window, cx| dialogs::keys::open(window, cx))
            .on_action(|_: &Minimize, window, _| window.minimize_window())
            .on_action(|_: &Zoom, window, _| window.zoom_window())
            .on_action(cx.listener(|this, _: &FindTool, window, cx| {
                palette::open(Purpose::Find, this, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ShowStart, window, cx| {
                this.show_start(window, cx);
            }))
            .on_action(cx.listener(|this, _: &FillFromClipboard, window, cx| {
                this.fill_from_clipboard(window, cx);
            }))
            .on_action(|_: &ToggleSidebar, _, cx| {
                Settings::update(cx, |values| values.hides_sidebar = !values.hides_sidebar);
            })
            .on_action(cx.listener(|this, _: &FocusSidebar, window, cx| {
                Settings::update(cx, |values| values.hides_sidebar = false);
                this.sidebar
                    .update(cx, |sidebar, cx| sidebar.focus(window, cx));
            }))
            .on_action(|_: &ToggleWrap, _, cx| {
                Settings::update(cx, |values| values.wraps_lines = !values.wraps_lines);
            })
            .on_action(move |_: &MatchSystem, _, cx| system(cx))
            .on_action(move |_: &UseLight, _, cx| light(cx))
            .on_action(move |_: &UseDark, _, cx| dark(cx))
            .on_action(|_: &LargerText, _, cx| {
                Settings::update(cx, |values| values.change_text_size(true));
            })
            .on_action(|_: &SmallerText, _, cx| {
                Settings::update(cx, |values| values.change_text_size(false));
            })
            .on_action(|_: &ResetTextSize, _, cx| {
                Settings::update(cx, Values::reset_text_size);
            })
    }

    /// Adds the commands of a tool. macOS disables their menu items on the start page.
    fn add_tool_commands<E: gpui_kit::InteractiveElement>(element: E, page: &Entity<Page>) -> E {
        let (run, stop, example, clear) = (page.clone(), page.clone(), page.clone(), page.clone());
        let (copy, next, previous, favorite) =
            (page.clone(), page.clone(), page.clone(), page.clone());
        element
            .on_action(move |_: &RunTool, window, cx| {
                if !repeats::is_repeat(cx) {
                    run.update(cx, |page, cx| page.run(window, cx));
                }
            })
            .on_action(move |_: &StopTool, window, cx| {
                stop.update(cx, |page, cx| page.stop(window, cx));
            })
            .on_action(move |_: &LoadExample, window, cx| {
                example.update(cx, |page, cx| page.load_example(window, cx));
            })
            .on_action(move |_: &ClearForm, window, cx| {
                clear.update(cx, |page, cx| page.clear(window, cx));
            })
            .on_action(move |_: &CopyResult, window, cx| {
                copy.update(cx, |page, cx| page.copy_result(window, cx));
            })
            .on_action(move |_: &NextMode, window, cx| {
                next.update(cx, |page, cx| page.step_mode(true, window, cx));
            })
            .on_action(move |_: &PreviousMode, window, cx| {
                previous.update(cx, |page, cx| page.step_mode(false, window, cx));
            })
            .on_action(move |_: &ToggleFavorite, _, cx| {
                let id = favorite.read(cx).tool().info().id;
                Settings::update(cx, |values| values.toggle_favorite(id));
            })
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (background, foreground, accent) = (theme.background, theme.foreground, theme.primary);
        let content = v_flex()
            .id("window")
            .group(DROP_GROUP)
            .key_context(WINDOW_CONTEXT)
            .track_focus(&self.focus)
            .size_full()
            .bg(background)
            .text_color(foreground)
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let is_press = matches!(event.keystroke.key.as_str(), "enter" | "space");
                this.pressed_button = is_press && !window.has_focused_input(cx);
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.receive(Clipping::Paths(paths.paths().to_vec()), window, cx);
            }));
        Self::add_app_commands(content, cx)
            .when_some(self.page(), |this, page| {
                let content = Self::add_tool_commands(this, page);
                match page.read(cx).hex(cx) {
                    Some(hex) => hex::add_commands(content, hex),
                    None if page.read(cx).can_find(cx) => {
                        let page = page.clone();
                        content.on_action(move |_: &Find, window, cx| {
                            page.update(cx, |page, cx| page.find(window, cx));
                        })
                    }
                    None => content,
                }
            })
            .child(self.render_title_bar(window, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(self.render_content(window, cx)),
            )
            .when(self.selected.is_none(), |this| {
                this.child(
                    div()
                        .absolute()
                        .inset_2()
                        .invisible()
                        .border_2()
                        .border_color(accent)
                        .bg(accent.opacity(0.12))
                        .group_drag_over::<ExternalPaths>(DROP_GROUP, |style| style.visible()),
                )
            })
    }
}
