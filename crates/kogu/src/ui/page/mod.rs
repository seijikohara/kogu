//! The page of a tool: its fields and its result.

mod defaults;
mod earlier;
mod render;
pub mod trash;

use std::sync::Arc;

use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, Pixels, Subscription, Window,
    component::resizable::ResizableState,
};
use kogu_form::{Arrangement, Form, FormEvent, Inputs, Options};
use kogu_report::{ReportEvent, ReportView};
use kogu_tool::{Choice, Clipping, Field, Input, Kind, Problem, Tool, Trigger};
use kogu_ui::notices;

use self::{
    defaults::Defaults,
    trash::{Question, Removal},
};
use super::{
    hex::{self, HexEvent, HexView},
    repeats,
    session::{SessionEvent, SessionView},
    sidebar::Activity,
};
use crate::{
    runner::{Finished, Runner},
    settings::Settings,
};

/// The number of the steps in which the values and the fields of a tool can depend on
/// each other.
const FIELD_STEPS: usize = 4;

/// What the user wants to do outside the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageEvent {
    /// Use a value of the result in another tool.
    Use(Clipping),
    /// The user loses something if the app ends now. `None` means that everything is on
    /// the disk.
    Unsaved(Option<String>),
}

/// What the page shows in the place of the result.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// The tool did not run for the present values yet.
    Nothing,
    /// The result for an input.
    Report(Input),
    Problem(Problem),
    /// The user stopped the tool.
    Stopped,
}

/// What the values mean for the tool. The page draws often, and a copy of a long text is
/// slow, so the page does not ask the form in each frame.
#[derive(Clone, Copy)]
struct State {
    mode: &'static str,
    trigger: Trigger,
    /// Whether each required field has a value.
    is_complete: bool,
    has_example: bool,
    large_fields: usize,
}

/// The page of a tool. It keeps the values and the result while another page is visible.
pub struct Page {
    tool: Arc<dyn Tool>,
    form: Entity<Form>,
    options: Entity<Options>,
    inputs: Entity<Inputs>,
    report: Entity<ReportView>,
    session: Entity<SessionView>,
    /// The editor that replaces the result of the hex tool.
    hex: Option<Entity<HexView>>,
    runner: Entity<Runner>,
    state: State,
    defaults: Defaults,
    outcome: Outcome,
    /// The input of an [`Outcome::Problem`] from the tool.
    failed: Option<Input>,
    /// Whether the outcome belongs to other values than the present ones, and only a click
    /// replaces it. The comparison of long texts is slow, so the drawing does not repeat it.
    is_outdated: bool,
    /// The number of the changes of the result. A question about its files belongs to one
    /// result.
    revision: usize,
    question: Option<Question>,
    removal: Option<Removal>,
    /// The width of the page in the previous frame.
    width: Option<Pixels>,
    /// The places of the borders between the fields and the result.
    columns: Entity<ResizableState>,
    rows: Entity<ResizableState>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PageEvent> for Page {}

impl State {
    /// Returns whether a change of a value runs the tool.
    fn runs_alone(self) -> bool {
        matches!(self.trigger, Trigger::Live | Trigger::Again { .. })
    }
}

impl Page {
    pub fn new(tool: Arc<dyn Tool>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let form = cx.new(|cx| Form::new(window, cx));
        let report = cx.new(|cx| ReportView::new(window, cx));
        let runner = cx.new(|_| Runner::new(tool.clone()));
        let subscriptions = vec![
            cx.subscribe_in(&form, window, Self::handle_form),
            cx.subscribe_in(&report, window, Self::handle_report),
            cx.subscribe_in(&runner, window, Self::handle_result),
            cx.observe(&runner, |_, _, cx| cx.notify()),
            cx.observe_global_in::<Settings>(window, Self::apply_wrap),
        ];
        let first = Input::new(tool.first_mode());
        let options = cx.new(|cx| Options::new(form.clone(), cx));
        let inputs = cx.new(|cx| Inputs::new(form.clone(), cx));
        let session = cx.new(|cx| {
            let (tool, form) = (tool.clone(), form.clone());
            SessionView::new(tool, form, options.clone(), inputs.clone(), window, cx)
        });
        cx.subscribe(&session, |_, _, event, cx| match event {
            SessionEvent::Changed => cx.notify(),
            SessionEvent::Use(clipping) => cx.emit(PageEvent::Use(clipping.clone())),
        })
        .detach();
        let hex = (tool.info().id == hex::TOOL).then(|| {
            let hex = cx.new(|cx| HexView::new(window, cx));
            cx.subscribe_in(&hex, window, Self::handle_hex).detach();
            // The sidebar shows a slow job of the editor.
            cx.observe(&hex, |_, _, cx| cx.notify()).detach();
            hex
        });
        let mut page = Self {
            options,
            inputs,
            session,
            hex,
            state: State {
                mode: first.mode(),
                trigger: tool.trigger(&first),
                is_complete: false,
                has_example: false,
                large_fields: 0,
            },
            defaults: Defaults::default(),
            tool,
            form,
            report,
            runner,
            outcome: Outcome::Nothing,
            failed: None,
            is_outdated: false,
            revision: 0,
            question: None,
            removal: None,
            width: None,
            columns: cx.new(|_| ResizableState::default()),
            rows: cx.new(|_| ResizableState::default()),
            _subscriptions: subscriptions,
        };
        page.apply_wrap(window, cx);
        page.load(first, window, cx);
        page
    }

    pub fn tool(&self) -> &Arc<dyn Tool> {
        &self.tool
    }

    pub fn form(&self) -> &Entity<Form> {
        &self.form
    }

    pub fn report(&self) -> &Entity<ReportView> {
        &self.report
    }

    pub fn session(&self) -> &Entity<SessionView> {
        &self.session
    }

    /// Returns the editor if it shows a file.
    pub fn hex(&self, cx: &App) -> Option<&Entity<HexView>> {
        self.hex.as_ref().filter(|hex| hex.read(cx).is_open())
    }

    fn is_session(&self) -> bool {
        matches!(self.state.trigger, Trigger::Session { .. })
    }

    /// Returns whether a tool with [`Trigger::Session`] runs. The values cannot change
    /// then.
    pub fn is_active(&self, cx: &App) -> bool {
        self.session.read(cx).is_active()
    }

    /// Tells the user why the values stay, and returns whether they stay.
    fn refuses_values(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let is_active = self.is_active(cx);
        if is_active {
            let title = format!("{} is active", self.tool.info().name);
            let stop = self.session.read(cx).stop_label();
            let message = format!("Select “{stop}” before you change the values.");
            notices::inform(title, message, window, cx);
        }
        is_active
    }

    pub fn runner(&self) -> &Entity<Runner> {
        &self.runner
    }

    /// Returns what the page shows. See [`Self::is_outdated`] for its values.
    pub fn outcome(&self) -> &Outcome {
        &self.outcome
    }

    /// Returns the mode and the present values.
    pub fn input(&self, cx: &App) -> Input {
        self.form.read(cx).input(cx)
    }

    /// Returns the identifier of the mode.
    pub fn mode(&self) -> &'static str {
        self.state.mode
    }

    /// Returns when the tool runs for the present values.
    pub fn trigger(&self) -> Trigger {
        self.state.trigger
    }

    /// Returns whether the tool has an example for the mode.
    pub fn has_example(&self) -> bool {
        self.state.has_example
    }

    /// Returns whether the page shows that the tool runs, so the user can stop it.
    pub fn is_slow(&self, cx: &App) -> bool {
        self.removal.is_some() || self.runner.read(cx).is_slow()
    }

    /// Returns whether the hex editor writes a file now.
    pub fn is_saving(&self, cx: &App) -> bool {
        self.hex
            .as_ref()
            .is_some_and(|hex| hex.read(cx).is_saving())
    }

    /// Returns what the tool does while the user can open another tool.
    pub fn activity(&self, cx: &App) -> Option<Activity> {
        let is_slow = |hex: &Entity<HexView>| hex.read(cx).is_slow();
        if self.is_active(cx) {
            Some(Activity::Active)
        } else if self.is_slow(cx) || self.hex.as_ref().is_some_and(is_slow) {
            Some(Activity::Running)
        } else {
            None
        }
    }

    /// Replaces all values, and runs the tool if it needs no click.
    pub fn load(&mut self, input: Input, window: &mut Window, cx: &mut Context<Self>) {
        if self.refuses_values(window, cx) {
            return;
        }
        self.defaults = Defaults::default();
        self.replace(input, window, cx);
    }

    fn replace(&mut self, input: Input, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.show_fields(input, window, cx);
        self.form
            .update(cx, |form, cx| form.show_problem(None, window, cx));
        self.session.update(cx, SessionView::forget_problem);
        if self.request_file(&input, window, cx) {
            return;
        }
        if self.state.runs_alone() && self.state.is_complete {
            self.runner
                .update(cx, |runner, cx| runner.run_now(input, cx));
        } else {
            self.forget_result(cx);
        }
        cx.notify();
    }

    /// Selects a mode. The texts, the files, and the choices of the user stay. The other
    /// fields get the defaults of the mode.
    pub fn set_mode(&mut self, mode: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.mode != mode && !self.refuses_values(window, cx) {
            let mut input = self.input(cx);
            input.set_mode(mode);
            self.defaults.change_mode();
            self.replace(input, window, cx);
        }
    }

    /// Selects the next or the previous mode.
    pub fn step_mode(&mut self, is_next: bool, window: &mut Window, cx: &mut Context<Self>) {
        let modes = self.tool.modes();
        let selected = |mode: &Choice| mode.id == self.state.mode;
        let Some(position) = modes.iter().position(selected) else {
            return;
        };
        let step = if is_next { 1 } else { modes.len() - 1 };
        self.set_mode(modes[(position + step) % modes.len()].id, window, cx);
    }

    /// Replaces all values with the example of the mode.
    pub fn load_example(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(input) = self.tool.example(self.state.mode) {
            self.load(input, window, cx);
        }
    }

    /// Replaces all values with the defaults of the mode.
    pub fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.load(Input::new(self.state.mode), window, cx);
        self.focus(window, cx);
    }

    /// Lets the hex editor show the file of the form. Returns `false` for another tool.
    fn request_file(&mut self, input: &Input, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(hex) = self.hex.clone() else {
            return false;
        };
        self.outcome = Outcome::Nothing;
        let path = input.paths("source").first().cloned();
        hex.update(cx, |hex, cx| hex.request(path, window, cx));
        cx.notify();
        true
    }

    fn handle_hex(
        &mut self,
        _: &Entity<HexView>,
        event: &HexEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            HexEvent::Source(path) => {
                let paths: Vec<_> = path.iter().cloned().collect();
                let input = self.input(cx).with("source", paths);
                self.show_fields(input, window, cx);
                self.outcome = Outcome::Nothing;
            }
            HexEvent::Failed(problem) => self.outcome = Outcome::Problem(problem.clone()),
            HexEvent::Unsaved(loss) => cx.emit(PageEvent::Unsaved(loss.clone())),
            HexEvent::Use(clipping) => cx.emit(PageEvent::Use(clipping.clone())),
        }
        cx.notify();
    }

    /// Runs the tool now. If a required field is empty, the page asks for its value.
    pub fn run(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_active(cx) {
            let input = self.input(cx);
            self.session
                .update(cx, |session, cx| session.perform(input, window, cx));
            return;
        }
        if self.hex(cx).is_some() {
            return;
        }
        let input = self.input(cx);
        let form = self.form.read(cx);
        if let Some(field) = input.first_missing(form.fields()) {
            let id = field.id;
            let problem = Problem::new(format!("{} has no value.", field.label)).in_field(id);
            self.form.update(cx, |form, cx| {
                form.show_problem(Some(&problem), window, cx);
                form.go_to(id, None, window, cx);
            });
            return;
        }
        if self.is_session() {
            self.session
                .update(cx, |session, cx| session.perform(input, window, cx));
            return;
        }
        if self.request_file(&input, window, cx) {
            return;
        }
        self.runner
            .update(cx, |runner, cx| runner.run_now(input, cx));
    }

    /// Stops the tool, or the check before files move to the Trash.
    pub fn stop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let has_stopped = self
            .session
            .update(cx, |session, cx| session.stop(window, cx));
        if has_stopped {
            return;
        }
        if let Some(hex) = &self.hex {
            hex.update(cx, |hex, cx| hex.stop(cx));
            return;
        }
        if let Some(removal) = &self.removal {
            removal.cancel();
        } else if self.runner.update(cx, |runner, cx| runner.cancel(cx)) {
            self.forget_result(cx);
            self.outcome = Outcome::Stopped;
            cx.notify();
        }
    }

    /// Copies the first value of the result.
    pub fn copy_result(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(hex) = self.hex(cx).cloned() {
            hex.update(cx, |hex, cx| hex.copy(window, cx));
            return;
        }
        let report = self.visible_report(cx).clone();
        let has_text = report.update(cx, |report, cx| report.copy_first(window, cx));
        if !has_text {
            notices::inform("The result has no text", "", window, cx);
        }
    }

    /// Returns the view of the result, or of the event that the user selected.
    fn visible_report<'a>(&'a self, cx: &'a App) -> &'a Entity<ReportView> {
        if self.is_session() {
            self.session.read(cx).report()
        } else {
            &self.report
        }
    }

    /// Returns whether the result has a table or a text for [`Self::find`].
    pub fn can_find(&self, cx: &App) -> bool {
        self.visible_report(cx).read(cx).can_find(cx)
    }

    /// Moves the focus to the filter of a table in the result, or to the search in a text.
    pub fn find(&self, window: &mut Window, cx: &mut Context<Self>) {
        let report = self.visible_report(cx).clone();
        report.update(cx, |report, cx| report.find(window, cx));
    }

    /// Moves the keyboard focus to the first field for a text.
    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        let is_focused = self
            .session
            .update(cx, |session, cx| session.focus(window, cx));
        if is_focused {
            return;
        }
        if let Some(hex) = self.hex(cx).cloned() {
            hex.update(cx, |hex, cx| hex.focus(window, cx));
            return;
        }
        self.form
            .update(cx, |form, cx| form.focus_first(window, cx));
    }

    /// Shows the fields for the values, and returns the values with all defaults.
    fn show_fields(
        &mut self,
        mut input: Input,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Input {
        let mut fields = self.tool.fields(&input);
        for _ in 0..FIELD_STEPS {
            self.defaults.renew(&fields, &mut input);
            input.complete(&fields);
            // A default can add a field.
            let next = self.tool.fields(&input);
            if next == fields {
                break;
            }
            fields = next;
        }
        self.defaults.remember(&fields, &input);
        self.state = State {
            mode: input.mode(),
            trigger: self.tool.trigger(&input),
            is_complete: input.first_missing(&fields).is_none(),
            has_example: self.tool.example(input.mode()).is_some(),
            large_fields: large_fields(&fields),
        };
        let arrangement = if self.state.large_fields > 1 {
            Arrangement::Row
        } else {
            Arrangement::Column
        };
        self.inputs
            .update(cx, |inputs, cx| inputs.set_arrangement(arrangement, cx));
        self.form.update(cx, |form, cx| {
            form.show(fields, input.clone(), window, cx);
        });
        self.compare(&input, cx);
        input
    }

    fn forget_result(&mut self, cx: &mut Context<Self>) {
        self.runner.update(cx, Runner::cancel);
        self.report.update(cx, ReportView::clear);
        self.outcome = Outcome::Nothing;
        self.is_outdated = false;
        self.revision += 1;
    }

    fn handle_form(
        &mut self,
        _: &Entity<Form>,
        event: &FormEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            FormEvent::Submit if repeats::is_repeat(cx) => {}
            FormEvent::Submit => self.run(window, cx),
            FormEvent::Changed => {
                let input = self.input(cx);
                let ran_alone = self.state.runs_alone();
                let input = self.show_fields(input, window, cx);
                if self.request_file(&input, window, cx) {
                    return;
                }
                // The result of the last click stays, with a mark.
                if !self.state.runs_alone() {
                    if ran_alone {
                        // A run without a click must not answer for the new values.
                        self.forget_result(cx);
                    }
                    self.mark_field(ran_alone, window, cx);
                } else {
                    if self.state.is_complete {
                        self.runner
                            .update(cx, |runner, cx| runner.run_later(input, cx));
                    } else {
                        self.form
                            .update(cx, |form, cx| form.show_problem(None, window, cx));
                        self.forget_result(cx);
                    }
                }
                cx.notify();
            }
        }
    }

    fn handle_result(
        &mut self,
        _: &Entity<Runner>,
        event: &Finished,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.revision += 1;
        let problem = match &event.result {
            Ok(report) => {
                let report = report.clone();
                self.report
                    .update(cx, |view, cx| view.show(report, window, cx));
                self.outcome = Outcome::Report(event.input.clone());
                None
            }
            Err(problem) => {
                self.report.update(cx, ReportView::clear);
                self.failed = Some(event.input.clone());
                self.outcome = if problem.is_canceled() {
                    Outcome::Stopped
                } else {
                    Outcome::Problem(problem.clone())
                };
                self.placed(problem, cx)
            }
        };
        let input = self.input(cx);
        self.compare(&input, cx);
        let problem = problem.filter(|_| !self.is_outdated);
        self.form.update(cx, |form, cx| {
            form.show_problem(problem.as_ref(), window, cx)
        });
        cx.notify();
    }

    /// Returns the part of a problem that belongs to its field: the message, and the link
    /// to the place. The page shows the hint, and all problems without a visible place.
    fn placed(&self, problem: &Problem, cx: &App) -> Option<Problem> {
        let form = self.form.read(cx);
        let field = problem.field.filter(|_| form.shows(problem))?;
        let has_file = !form.input(cx).paths(field).is_empty();
        let is_placed = !problem.is_canceled() && problem.place.is_some() && !has_file;
        is_placed.then(|| problem.clone().hint(""))
    }

    fn handle_report(
        &mut self,
        _: &Entity<ReportView>,
        event: &ReportEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            ReportEvent::Use(clipping) => cx.emit(PageEvent::Use(clipping.clone())),
            ReportEvent::Trash(_) if self.is_outdated => self.refuse_removal(window, cx),
            ReportEvent::Trash(paths) => self.ask_to_remove(paths.clone(), window, cx),
        }
    }

    fn apply_wrap(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_on = Settings::get(cx).wraps_lines;
        self.form
            .update(cx, |form, cx| form.set_wrap(is_on, window, cx));
        for report in [&self.report, self.session.read(cx).report()].map(Entity::clone) {
            report.update(cx, |report, cx| report.set_wrap(is_on, window, cx));
        }
    }
}

/// Returns the number of the fields that need a large area.
fn large_fields(fields: &[Field]) -> usize {
    let is_large = |field: &&Field| {
        matches!(
            field.kind,
            Kind::Text { .. } | Kind::Content { .. } | Kind::Paths { .. }
        )
    };
    fields.iter().filter(is_large).count()
}
