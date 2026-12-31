//! The page of a tool that stays active between two clicks.
//!
//! The view follows only [`Session`] and its events, so it has no
//! code for a single tool. An active tool continues while another page is visible.

mod composer;
mod connection;
mod detail;
mod history;
mod list;
pub mod log;
mod render;

use std::{
    sync::Arc,
    time::{Duration, SystemTime},
};

use gpui_kit::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, Pixels, SharedString,
    Subscription, Task, UniformListScrollHandle, Window,
    component::{WindowExt as _, input::InputState, resizable::ResizableState},
};
use kogu_form::{Form, Inputs, Options};
use kogu_report::{ReportEvent, ReportView};
use kogu_tool::{Clipping, Direction, Input, Problem, Session, Tool, Trigger};

use self::{composer::Composer, connection::Connection, log::Log};
use crate::{
    runner::{SLOW_AFTER, failure},
    work::{self, Panicked},
};

/// The time in which the view collects events before it shows them.
pub const BATCH: Duration = Duration::from_millis(50);
/// The time after which the view explains that the tool still stops.
pub const SLOW_STOP: Duration = Duration::from_secs(2);

/// What happens to the page around the view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionEvent {
    /// The tool started or ended.
    Changed,
    /// Use a part of an event in another tool.
    Use(Clipping),
}

/// The state of the tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Idle,
    /// The function [`Tool::start`] runs. The value tells whether it needs a long time.
    Starting(bool),
    Active,
    /// The tool ends. The value tells whether it needs a long time.
    Stopping(bool),
}

/// The texts of the buttons.
#[derive(Clone, Copy)]
struct Labels {
    start: &'static str,
    stop: &'static str,
    can_send: bool,
}

/// The connection of a tool with [`Trigger::Session`], and its events.
pub struct SessionView {
    tool: Arc<dyn Tool>,
    form: Entity<Form>,
    options: Entity<Options>,
    inputs: Entity<Inputs>,
    phase: Phase,
    connection: Option<Connection>,
    /// The values of the last start. The form is not visible while the tool is active.
    input: Input,
    /// The last event with [`Direction::State`] of the last start.
    state: Option<(SharedString, SystemTime)>,
    /// Whether the last run ended without the user.
    ended_alone: bool,
    /// The reason why the tool did not start.
    problem: Option<Problem>,
    log: Log,
    filter: Entity<InputState>,
    focus: FocusHandle,
    /// Tells whether the window shows the view. It never has the focus.
    marker: FocusHandle,
    scroll: UniformListScrollHandle,
    /// The event that the user selected. Without one, the view shows the last event.
    selected: Option<u64>,
    /// The number of the new rows below the visible ones.
    unseen: usize,
    report: Entity<ReportView>,
    /// The event in the report.
    shown: Option<u64>,
    composer: Composer,
    /// The width of the view in the previous frame.
    width: Option<Pixels>,
    columns: Entity<ResizableState>,
    rows: Entity<ResizableState>,
    /// The end of the tasks discards the later events.
    work: Option<Task<()>>,
    watch: Option<Task<()>>,
    events: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<SessionEvent> for SessionView {}

impl SessionView {
    pub fn new(
        tool: Arc<dyn Tool>,
        form: Entity<Form>,
        options: Entity<Options>,
        inputs: Entity<Inputs>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder("Filter the events"));
        let report = cx.new(|cx| ReportView::new(window, cx));
        let composer = Composer::new(window, cx);
        let subscriptions = vec![
            cx.subscribe_in(&filter, window, Self::handle_filter),
            cx.subscribe(&report, |_, _, event, cx| match event {
                ReportEvent::Use(clipping) => cx.emit(SessionEvent::Use(clipping.clone())),
                ReportEvent::Trash(_) => ::log::warn!("an event has files for the Trash"),
            }),
            cx.subscribe(composer.text(), Self::handle_text),
        ];
        Self {
            tool,
            form,
            options,
            inputs,
            phase: Phase::Idle,
            connection: None,
            input: Input::default(),
            state: None,
            ended_alone: false,
            problem: None,
            log: Log::default(),
            filter,
            focus: cx.focus_handle(),
            marker: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            selected: None,
            unseen: 0,
            report,
            shown: None,
            composer,
            width: None,
            columns: cx.new(|_| ResizableState::default()),
            rows: cx.new(|_| ResizableState::default()),
            work: None,
            watch: None,
            events: None,
            _subscriptions: subscriptions,
        }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Returns whether the tool runs. The user cannot change the values then.
    pub fn is_active(&self) -> bool {
        self.phase != Phase::Idle
    }

    /// Returns whether the view shows the values without their fields. A start that ends
    /// at once does not hide the fields.
    fn is_locked(&self) -> bool {
        !matches!(self.phase, Phase::Idle | Phase::Starting(false))
    }

    pub fn log(&self) -> &Log {
        &self.log
    }

    pub fn report(&self) -> &Entity<ReportView> {
        &self.report
    }

    pub fn problem(&self) -> Option<&Problem> {
        self.problem.as_ref()
    }

    /// Removes the reason why the tool did not start.
    pub fn forget_problem(&mut self, cx: &mut Context<Self>) {
        self.problem = None;
        cx.notify();
    }

    /// Returns the number of the new events below the visible ones.
    pub fn unseen(&self) -> usize {
        self.unseen
    }

    /// Returns the text of the button that stops the tool.
    pub fn stop_label(&self) -> &'static str {
        self.labels(&self.input).stop
    }

    fn labels(&self, input: &Input) -> Labels {
        match self.tool.trigger(input) {
            Trigger::Session {
                start,
                stop,
                can_send,
            } => Labels {
                start,
                stop,
                can_send,
            },
            // The page shows the view only for the first case.
            _ => Labels {
                start: "Start",
                stop: "Stop",
                can_send: false,
            },
        }
    }

    /// Moves the keyboard focus to the part that the user needs first. Returns `false` if
    /// the form needs the focus.
    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.is_locked() {
            return false;
        }
        if self.shows_composer() {
            self.composer.focus(window, cx);
        } else {
            self.focus.focus(window, cx);
        }
        true
    }

    fn shows_composer(&self) -> bool {
        self.phase == Phase::Active && self.labels(&self.input).can_send
    }

    /// Starts the tool, or sends the text if the tool is already active.
    pub fn perform(&mut self, input: Input, window: &mut Window, cx: &mut Context<Self>) {
        match self.phase {
            Phase::Idle => self.start(input, window, cx),
            Phase::Active if self.shows_composer() => self.send(window, cx),
            _ => {}
        }
    }

    fn start(&mut self, input: Input, window: &mut Window, cx: &mut Context<Self>) {
        let connection = Connection::default();
        let (tool, sink) = (self.tool.clone(), connection.inbox.sink());
        let control = connection.control.clone();
        self.input = input.clone();
        self.connection = Some(connection);
        self.state = None;
        self.ended_alone = false;
        self.problem = None;
        self.form
            .update(cx, |form, cx| form.show_problem(None, window, cx));
        let start = work::perform(move || tool.start(&input, sink, &control), cx);
        self.work = Some(cx.spawn_in(window, async move |this, cx| {
            let result = start.await;
            // The window can be closed. The end of the result then stops the tool.
            let _ = this.update_in(cx, |this, window, cx| {
                this.finish_start(result, window, cx);
            });
        }));
        self.set_phase(Phase::Starting(false), cx);
        self.watch(Phase::Starting(true), SLOW_AFTER, cx);
    }

    fn finish_start(
        &mut self,
        result: Result<Result<Box<dyn Session>, Problem>, Panicked>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_canceled = matches!(self.phase, Phase::Stopping(_));
        let result = result.unwrap_or_else(|Panicked| Err(failure(self.tool.as_ref())));
        match (result, &self.connection) {
            (Ok(session), Some(connection)) => {
                connection.hold(session);
                if is_canceled {
                    self.release(window, cx);
                } else {
                    self.set_phase(Phase::Active, cx);
                    self.offer_composer(window, cx);
                    self.follow_events(window, cx);
                }
            }
            (Err(problem), _) => {
                self.take_events(window, cx);
                self.finish(cx);
                if !is_canceled && !problem.is_canceled() {
                    self.show_problem(problem, window, cx);
                }
            }
            (Ok(_), None) => self.finish(cx),
        }
    }

    /// Moves the keyboard focus to the field for the messages. The button that started the
    /// tool disappeared, so a user without a mouse would need many steps to the field.
    fn offer_composer(&self, window: &mut Window, cx: &mut Context<Self>) {
        // The user can open another tool or a dialog during a slow start.
        let is_visible = self.marker.is_rendered(window) && !window.has_active_dialog(cx);
        if is_visible && self.shows_composer() && !window.has_focused_input(cx) {
            self.composer.focus(window, cx);
        }
    }

    fn show_problem(&mut self, problem: Problem, window: &mut Window, cx: &mut Context<Self>) {
        let place = problem.place.clone();
        self.form.update(cx, |form, cx| {
            if let Some(field) = problem.field.filter(|_| form.shows(&problem)) {
                // Without a place, the view shows the message below the form.
                let marked = place.is_some().then_some(&problem);
                form.show_problem(marked, window, cx);
                form.go_to(field, place, window, cx);
            } else {
                form.focus_first(window, cx);
            }
        });
        self.problem = Some(problem);
        cx.notify();
    }

    /// Stops the tool. An active start ends as soon as the tool notices the request.
    /// Returns `false` if there is nothing to stop.
    pub fn stop(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match self.phase {
            Phase::Starting(_) => {
                if let Some(connection) = &self.connection {
                    connection.control.cancel();
                }
                self.set_phase(Phase::Stopping(false), cx);
                self.watch(Phase::Stopping(true), SLOW_STOP, cx);
            }
            Phase::Active => self.release(window, cx),
            Phase::Idle | Phase::Stopping(_) => return false,
        }
        true
    }

    /// Ends the tool in the background.
    fn release(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(connection) = &self.connection else {
            return;
        };
        let stop = work::perform(connection.stopper(), cx);
        self.work = Some(cx.spawn_in(window, async move |this, cx| {
            // A panic also ends the tool.
            let _ = stop.await;
            // A thread of the tool can still send its last event.
            cx.background_executor().timer(BATCH).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.take_events(window, cx);
                this.finish(cx);
            });
        }));
        if !matches!(self.phase, Phase::Stopping(_)) {
            self.set_phase(Phase::Stopping(false), cx);
            self.watch(Phase::Stopping(true), SLOW_STOP, cx);
        }
    }

    /// Forgets the connection. The later events disappear.
    fn finish(&mut self, cx: &mut Context<Self>) {
        self.events = None;
        self.watch = None;
        self.connection = None;
        self.set_phase(Phase::Idle, cx);
    }

    fn set_phase(&mut self, phase: Phase, cx: &mut Context<Self>) {
        self.phase = phase;
        cx.emit(SessionEvent::Changed);
        cx.notify();
    }

    /// Changes to a slow phase after a time, unless the tool is faster.
    fn watch(&mut self, slow: Phase, time: Duration, cx: &mut Context<Self>) {
        self.watch = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(time).await;
            // The window can be closed.
            let _ = this.update(cx, |this, cx| this.set_phase(slow, cx));
        }));
    }

    /// Shows the events until the tool ends. Without an event, no timer runs.
    fn follow_events(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.watch = None;
        let Some(connection) = &self.connection else {
            return;
        };
        let mut wake = connection.inbox.announce();
        self.events = Some(cx.spawn_in(window, async move |this, cx| {
            while wake.recv().await.is_ok() {
                cx.background_executor().timer(BATCH).await;
                let update = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                    this.take_events(window, cx);
                    this.check_end(window, cx);
                };
                if this.update_in(cx, update).is_err() {
                    break;
                }
            }
        }));
        self.take_events(window, cx);
        self.check_end(window, cx);
    }

    /// Notices that the tool ended without the user. A tool sends an event after its end.
    fn check_end(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let connection = self.connection.as_ref();
        if self.phase == Phase::Active && connection.is_some_and(Connection::has_ended) {
            self.ended_alone = true;
            self.release(window, cx);
        }
    }

    fn take_events(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(connection) = &self.connection else {
            return;
        };
        let (events, lost) = connection.inbox.take();
        if events.is_empty() {
            return;
        }
        let states = events.iter().rev();
        let state = states
            .filter(|event| event.direction == Direction::State)
            .map(|event| (event.title.clone().into(), event.time))
            .next();
        self.state = state.or(self.state.take());
        let is_at_end = self.is_at_end();
        let change = self.log.add(events, lost);
        self.follow(is_at_end, change);
        self.show_event(window, cx);
        cx.notify();
    }
}
