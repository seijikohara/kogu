//! The runs of a tool without a window.

use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, Mutex},
};

use kogu::{
    runner::{Finished, LIVE_DELAY, MAX_UNFINISHED, Runner, SLOW_AFTER},
    work::Held,
};
use kogu_tool::{Control, Field, Info, Language, Problem, Progress, Report, Text};

use super::*;

/// Remembers its runs. Returns the text, and panics for `panic`.
#[derive(Clone, Default)]
struct Echo {
    runs: Arc<Mutex<Vec<(String, Control)>>>,
}

impl Tool for Echo {
    fn info(&self) -> &'static Info {
        tools::all()[0].info()
    }

    fn fields(&self, _: &Input) -> Vec<Field> {
        vec![Field::line("source", "Text")]
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        let text = input.text("source").to_owned();
        let run = (text.clone(), control.clone());
        self.runs.lock().unwrap().push(run);
        control.check()?;
        assert_ne!(text, "panic", "the tool is wrong");
        Ok(Report::new().with(Text::new("", text, Language::Plain, "echo")))
    }
}

struct Bench<'a> {
    cx: &'a mut TestAppContext,
    held: Held,
    echo: Echo,
    runner: Entity<Runner>,
    /// The results that arrived.
    results: Rc<RefCell<Vec<Result<String, Problem>>>>,
}

impl<'a> Bench<'a> {
    fn new(cx: &'a mut TestAppContext) -> Self {
        let held = cx.update(Held::install);
        let echo = Echo::default();
        let runner = cx.new(|_| Runner::new(Arc::new(echo.clone())));
        let results: Rc<RefCell<Vec<_>>> = Rc::default();
        cx.update(|cx| {
            let results = results.clone();
            let keep = move |_: Entity<Runner>, event: &Finished, _: &mut App| {
                let result = event.result.clone();
                let text = result.map(|report| report.first_text().to_owned());
                results.borrow_mut().push(text);
            };
            cx.subscribe(&runner, keep).detach();
        });
        Self {
            cx,
            held,
            echo,
            runner,
            results,
        }
    }

    fn update<R>(&mut self, act: impl FnOnce(&mut Runner, &mut Context<Runner>) -> R) -> R {
        let result = self.runner.update(self.cx, act);
        self.cx.run_until_parked();
        result
    }

    fn change(&mut self, text: &str) {
        let input = Input::new("").with("source", text);
        self.update(|runner, cx| runner.run_later(input, cx));
    }

    fn wait(&mut self, time: Duration) {
        self.cx.executor().advance_clock(time);
        self.cx.run_until_parked();
    }

    /// Runs the oldest waiting job.
    fn finish(&mut self) {
        assert!(self.held.run_next(), "no job waits");
        self.cx.run_until_parked();
    }

    fn texts(&self) -> Vec<String> {
        let results = self.results.borrow();
        results
            .iter()
            .filter_map(|text| text.clone().ok())
            .collect()
    }
}

#[gpui_kit::test]
fn several_changes_cause_one_run(cx: &mut TestAppContext) {
    let mut bench = Bench::new(cx);
    for text in ["a", "ab", "abc"] {
        bench.change(text);
        bench.wait(LIVE_DELAY / 2);
    }
    assert_eq!(bench.held.count(), 0);
    bench.wait(LIVE_DELAY);
    assert_eq!(bench.held.count(), 1);
    bench.finish();
    assert_eq!(bench.texts(), ["abc"]);
    assert!(!bench.update(|runner, _| runner.is_active()));
}

#[gpui_kit::test]
fn an_old_result_never_arrives(cx: &mut TestAppContext) {
    let mut bench = Bench::new(cx);
    bench.change("old");
    bench.wait(LIVE_DELAY);
    // The tool already runs when the next change arrives.
    bench.change("new");
    bench.finish();
    let runs = bench.echo.runs.lock().unwrap().clone();
    assert_eq!(runs[0].0, "old");
    assert!(runs[0].1.is_canceled(), "the next change cancels the tool");
    assert!(bench.results.borrow().is_empty());
    bench.wait(LIVE_DELAY);
    bench.finish();
    assert_eq!(bench.texts(), ["new"]);
}

#[gpui_kit::test]
fn a_canceled_tool_sends_no_result(cx: &mut TestAppContext) {
    let mut bench = Bench::new(cx);
    bench.change("waits");
    assert!(bench.update(|runner, cx| runner.cancel(cx)));
    bench.wait(LIVE_DELAY);
    assert_eq!(bench.held.count(), 0, "the run did not start yet");
    let input = Input::new("").with("source", "runs");
    bench.update(|runner, cx| runner.run_now(input, cx));
    assert!(bench.update(|runner, cx| runner.cancel(cx)));
    assert!(!bench.update(|runner, cx| runner.cancel(cx)));
    bench.finish();
    assert!(bench.echo.runs.lock().unwrap()[0].1.is_canceled());
    assert!(bench.results.borrow().is_empty());
}

#[gpui_kit::test]
fn a_panic_is_a_problem_without_the_input(cx: &mut TestAppContext) {
    let mut bench = Bench::new(cx);
    for text in ["panic", "works"] {
        bench.change(text);
        bench.wait(LIVE_DELAY);
        bench.finish();
    }
    let results = bench.results.borrow();
    let problem = results[0].clone().unwrap_err();
    assert_eq!(
        problem.message,
        "Letter case failed because of an error in Kogu."
    );
    assert_eq!(results[1].as_deref(), Ok("works"));
}

#[gpui_kit::test]
fn only_a_slow_tool_shows_its_progress(cx: &mut TestAppContext) {
    let mut bench = Bench::new(cx);
    bench.change("slow");
    bench.wait(LIVE_DELAY);
    let report = |runner: &Runner, done| {
        let progress = Progress {
            done,
            total: Some(4),
            text: format!("{done} files"),
        };
        runner.control().unwrap().report(progress);
    };
    bench.update(|runner, _| report(runner, 1));
    bench.wait(SLOW_AFTER - Duration::from_millis(1));
    bench.update(|runner, _| {
        assert!(!runner.is_slow());
        assert_eq!(runner.progress(), None);
    });
    bench.wait(Duration::from_millis(1));
    bench.update(|runner, _| {
        assert!(runner.is_slow());
        assert_eq!(runner.progress().unwrap().done, 1);
        report(runner, 3);
    });
    bench.wait(Duration::from_millis(100));
    assert_eq!(bench.update(|runner, _| runner.progress().unwrap().done), 3);
    // The sign stays during the next run, so it does not flicker while the user types.
    bench.change("slower");
    assert!(bench.update(|runner, _| runner.is_slow()));
    bench.finish();
    bench.wait(LIVE_DELAY);
    bench.finish();
    bench.update(|runner, _| assert!(!runner.is_slow() && runner.progress().is_none()));
    assert_eq!(bench.texts(), ["slower"]);
}

#[gpui_kit::test]
fn a_run_waits_for_the_end_of_an_earlier_one(cx: &mut TestAppContext) {
    let mut bench = Bench::new(cx);
    // The tool does not notice that the runs are canceled.
    for number in 0..MAX_UNFINISHED {
        bench.change(&number.to_string());
        bench.wait(LIVE_DELAY);
    }
    assert_eq!(bench.held.count(), MAX_UNFINISHED);
    assert!(!bench.update(|runner, _| runner.is_waiting()));
    for text in ["next", "last"] {
        bench.change(text);
        bench.wait(LIVE_DELAY + SLOW_AFTER);
        assert_eq!(bench.held.count(), MAX_UNFINISHED);
        assert!(bench.update(|runner, _| runner.is_waiting() && runner.is_slow()));
    }
    bench.finish();
    assert!(bench.results.borrow().is_empty(), "nobody wants the result");
    assert!(!bench.update(|runner, _| runner.is_waiting()));
    assert_eq!(bench.held.count(), MAX_UNFINISHED);
    for _ in 0..MAX_UNFINISHED {
        bench.finish();
    }
    assert_eq!(bench.texts(), ["last"]);

    // A canceled run does not start later.
    for number in 0..=MAX_UNFINISHED {
        bench.change(&number.to_string());
        bench.wait(LIVE_DELAY);
    }
    assert!(bench.update(|runner, cx| runner.cancel(cx)));
    while bench.held.run_next() {
        bench.cx.run_until_parked();
    }
    assert_eq!(bench.texts(), ["last"]);
    bench.change("again");
    bench.wait(LIVE_DELAY);
    bench.finish();
    assert_eq!(bench.texts(), ["last", "again"]);
}
