//! The tool that explains cron expressions.

mod build;
mod dialect;
mod explain;
mod runs;
mod schedule;
#[cfg(test)]
mod tests;
mod unit;

use jiff::tz::TimeZone;
use kogu_tool::{
    Cell, Choice, Clip, Column, Confidence, Control, Fact, Field, Group, Info, Input, Language,
    Problem, Recognition, Report, Table, Text, Tone, Tool,
};

use crate::{
    clock::{self, Clock},
    date_time::weekday_name,
    zone,
};
use dialect::Dialect;
use schedule::{Expression, Plan, Schedule};
use unit::Unit;

static INFO: Info = Info {
    id: "cron",
    name: "Cron",
    summary: "Explain cron expressions, and show the next runs",
    group: Group::Numbers,
    keywords: &[
        "crontab",
        "schedule",
        "kubernetes",
        "github actions",
        "quartz",
    ],
    icon: "calendar-clock",
    contacts: None,
};

const READ: &str = "read";
const BUILD: &str = "build";
const MODES: &[Choice] = &[Choice::new(READ, "Read"), Choice::new(BUILD, "Build")];
const DIALECTS: &[Choice] = &[
    Dialect::Unix.choice(),
    Dialect::Seconds.choice(),
    Dialect::Quartz.choice(),
    Dialect::Aws.choice(),
];
const DETECTED_DIALECTS: &[Choice] = &[
    Choice::new("detect", "Detect"),
    Dialect::Unix.choice(),
    Dialect::Seconds.choice(),
    Dialect::Quartz.choice(),
    Dialect::Aws.choice(),
];
const EXPRESSIONS: &[&str] = &[
    "*/5 * * * *",
    "0 9 * * 1-5",
    "0 0 1 * *",
    "@daily",
    "0 15 10 L * ?",
    "rate(5 minutes)",
];

/// The number of runs in the table.
const RUNS: usize = 10;
/// The longest text that the start page reads as an expression.
const RECOGNIZED_LENGTH: usize = 128;

/// Explains cron expressions.
#[derive(Debug)]
pub(crate) struct Cron {
    /// Returns the present time and the time zone of the user.
    pub(crate) clock: fn() -> Clock,
}

impl Tool for Cron {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn modes(&self) -> &'static [Choice] {
        MODES
    }

    fn fields(&self, input: &Input) -> Vec<Field> {
        let mut fields = if input.mode() == BUILD {
            build::fields(input)
        } else {
            vec![
                Field::line("source", "Expression")
                    .hint("Such as 0 9 * * 1-5")
                    .suggest(EXPRESSIONS),
            ]
        };
        let dialects = if input.mode() == BUILD {
            DIALECTS
        } else {
            DETECTED_DIALECTS
        };
        fields.push(Field::choice("dialect", "Format", dialects));
        fields.push(zone::field());
        fields
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        let clock = (self.clock)();
        let zone = Zone {
            zone: zone::read(input.text("zone"), &clock)?,
            is_default: input.text("zone").trim().is_empty(),
        };
        let selected = Dialect::from_id(input.choice("dialect"));
        if input.mode() == BUILD {
            let dialect = selected.unwrap_or(Dialect::Unix);
            let text = build::expression(input, dialect);
            let expression = schedule::read(&text, selected)?;
            let report =
                Report::new().with(Text::new("Expression", text, Language::Plain, "expression"));
            return describe(report, &expression, selected, &clock, &zone, control);
        }
        let expression = schedule::read(input.text("source"), selected)
            .map_err(|problem| problem.in_field("source"))?;
        describe(Report::new(), &expression, selected, &clock, &zone, control)
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Text(text) = clip else {
            return None;
        };
        if text.len() > RECOGNIZED_LENGTH || text.contains('\n') {
            return None;
        }
        let expression = schedule::read(text, None).ok()?;
        // A command after the fields makes the text a line of a crontab.
        if expression.command.is_some() {
            return None;
        }
        let has_name = text.starts_with('@') || text.ends_with(')');
        let confidence = if has_name {
            Confidence::Certain
        } else {
            Confidence::Likely
        };
        let explanation = explain::plan(&expression.plan);
        let explanation = explanation.trim_end_matches('.');
        let first = explanation.get(..1)?.to_ascii_lowercase();
        let description = format!("Cron expression, {first}{}", &explanation[1..]);
        let input = Input::new(READ).with("source", text);
        Some(Recognition::new(confidence, description, input))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        let input = Input::new(mode);
        Some(if mode == BUILD {
            input
                .with_choice("every", "week")
                .with_choice("weekday", "workdays")
                .with("minute", 30)
        } else {
            input.with("source", "*/15 9-17 * * MON-FRI")
        })
    }
}

/// The time zone for the runs.
struct Zone {
    zone: TimeZone,
    /// Whether the user selected no time zone, so the zone is the one of the Mac.
    is_default: bool,
}

fn describe(
    mut report: Report,
    expression: &Expression,
    selected: Option<Dialect>,
    clock: &Clock,
    Zone { zone, is_default }: &Zone,
    control: &Control,
) -> Result<Report, Problem> {
    let runs = runs::next(&expression.plan, clock.now, zone, RUNS, control)?;
    report = report.note(Tone::Plain, explain::plan(&expression.plan));
    let is_never = match &expression.plan {
        Plan::Schedule(schedule) => {
            for caution in cautions(schedule, runs.times.is_empty()) {
                report = report.note(Tone::Caution, caution);
            }
            runs.times.is_empty()
        }
        Plan::Interval(_) => {
            report = report.note(
                Tone::Plain,
                "The first run depends on the start of the schedule. The table uses the present \
                 time as the start.",
            );
            false
        }
        Plan::Startup => true,
    };
    for caution in &runs.cautions {
        report = report.note(Tone::Caution, caution);
    }
    if !is_never {
        report.push(table(&runs.times, clock));
    }
    let is_schedule = matches!(expression.plan, Plan::Schedule(_));
    if expression.dialect == Dialect::Unix && is_schedule && *is_default {
        report = report.note(
            Tone::Plain,
            "The table uses the time zone of this Mac. The server decides the time zone of the \
             job. GitHub Actions uses UTC.",
        );
    }
    if expression.dialect == Dialect::Aws {
        report = report.note(
            Tone::Plain,
            "A rule of Amazon EventBridge uses UTC. A schedule of EventBridge Scheduler can use \
             another time zone.",
        );
    }
    let format = Fact::new("Format", expression.dialect.choice().label);
    let mut facts = vec![
        if selected.is_none() {
            format.note("detected")
        } else {
            format
        },
        Fact::new("Time zone", zone::name(zone)),
    ];
    if let Some(long) = expression.long_form {
        facts.push(Fact::new("Same as", long));
    }
    if let Some(command) = &expression.command {
        facts.push(Fact::new("Command", command));
    }
    if let Plan::Schedule(schedule) = &expression.plan {
        let entries = schedule.entries.iter().map(|entry| {
            Fact::new(entry.unit.title(), &entry.text).note(explain::field(entry, schedule.dialect))
        });
        report = report.facts("Fields", entries.collect());
    }
    Ok(report.facts("Information", facts))
}

fn table(times: &[jiff::ZonedDateTime], clock: &Clock) -> Table {
    let mut last = None;
    let rows = times.iter().map(|time| {
        let instant = time.timestamp();
        let from_now = instant.as_second() - clock.now.as_second();
        let interval = last.map(|last| instant.as_second() - last);
        last = Some(instant.as_second());
        vec![
            time.strftime("%Y-%m-%d %H:%M:%S %:z").to_string().into(),
            weekday_name(time.weekday()).into(),
            Cell::ordered(clock.distance(instant), from_now as f64),
            interval.map_or_else(Cell::default, |interval| {
                Cell::ordered(clock::duration(interval), interval as f64)
            }),
        ]
    });
    Table {
        title: "Next runs".to_owned(),
        rows: rows.collect(),
        columns: vec![
            Column::code("Time"),
            Column::new("Weekday"),
            Column::new("From now"),
            Column::new("Interval"),
        ],
    }
}

/// Returns sentences about the parts of an expression that often surprise the user.
fn cautions(schedule: &Schedule, is_never: bool) -> Vec<String> {
    let mut cautions = Vec::new();
    if is_never {
        cautions.push("The job never runs, because no future date matches the fields.".to_owned());
    }
    let days = [Unit::Day, Unit::Weekday].map(|unit| schedule.entry(unit));
    if days.iter().flatten().all(|entry| !entry.is_any()) {
        cautions.push(
            match (explain::needs_both_days(schedule), schedule.dialect) {
                (true, _) => {
                    "Cron on Linux requires both days, because one of the fields starts with \
                          an asterisk. Kubernetes requires only one of the days."
                        .to_owned()
                }
                (false, Dialect::Seconds) => "The job runs if either the day of the month or the \
                                          weekday matches. The Java library Spring requires both."
                    .to_owned(),
                _ => {
                    "The job runs if either the day of the month or the weekday matches.".to_owned()
                }
            },
        );
    }
    for (unit, size, next) in [
        (Unit::Second, 60, "minute"),
        (Unit::Minute, 60, "hour"),
        (Unit::Hour, 24, "day"),
    ] {
        let part = schedule.entry(unit).and_then(schedule::Entry::single);
        let step = part.filter(|part| part.is_all).map_or(1, |part| part.step);
        if size % step != 0 {
            cautions.push(format!(
                "The interval at the end of each {next} is shorter, because {step} does not \
                 divide {size}."
            ));
        }
    }
    let has_open_part = schedule
        .entries
        .iter()
        .any(|entry| entry.parts.iter().any(|part| part.is_open));
    if has_open_part && schedule.dialect == Dialect::Unix {
        cautions.push(
            "Some versions of cron do not accept a step after one number. Write a range before \
             the slash."
                .to_owned(),
        );
    }
    let has_mark = schedule.entries.iter().any(|entry| entry.text == "?");
    if has_mark && schedule.dialect == Dialect::Unix {
        cautions.push("Kubernetes accepts a question mark, but cron on Linux does not.".to_owned());
    }
    if let [Some(day), Some(weekday)] = days
        && weekday.is_any()
        && day.specials.is_empty()
        && !is_never
        && let Some(first) = day.values.first()
        && schedule
            .values(Unit::Month)
            .iter()
            .any(|month| *first > shortest_month(*month))
    {
        cautions.push(format!("A month without the day {first} has no run."));
    }
    cautions
}

/// Returns the lowest number of days that a month has.
fn shortest_month(month: u16) -> u16 {
    match month {
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
