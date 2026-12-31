//! The expected runs are from a search through all minutes with `datetime` of Python 3.
//! The rules of the forms are from `man 5 crontab`, the documentation of the Quartz class
//! `CronExpression`, and the user guide of Amazon EventBridge.

use kogu_tool::{
    Clip, Confidence, Input, Part, Problem, Report, Tone, Tool as _,
    testing::{self, run},
};

use super::{BUILD, Cron, READ};
use crate::clock::Clock;

const TOOL: Cron = Cron {
    clock: Clock::fixed,
};

fn read(source: &str) -> Result<Report, Problem> {
    run(&TOOL, Input::new(READ).with("source", source))
}

fn notes(report: &Report) -> Vec<&str> {
    let notes = report.parts.iter().filter_map(|part| match part {
        Part::Note(note) => Some(note.text.as_str()),
        _ => None,
    });
    notes.collect()
}

fn explain(source: &str) -> String {
    let report = read(source).unwrap_or_else(|problem| panic!("{source}: {problem:?}"));
    notes(&report)[0].to_owned()
}

fn cautions(source: &str) -> String {
    let report = read(source).unwrap();
    let notes = report.parts.iter().filter_map(|part| match part {
        Part::Note(note) if note.tone == Tone::Caution => Some(note.text.as_str()),
        _ => None,
    });
    notes.collect::<Vec<_>>().join("\n")
}

/// Returns the times in the table without their offsets.
fn runs_of(report: &Report) -> Vec<String> {
    let table = report.parts.iter().find_map(|part| match part {
        Part::Table(table) => Some(table),
        _ => None,
    });
    let rows = table.map(|table| table.rows.as_slice()).unwrap_or_default();
    rows.iter()
        .map(|row| row[0].text[..19].to_owned())
        .collect()
}

#[track_caller]
fn check_runs(source: &str, expected: &[&str]) {
    let runs = runs_of(&read(source).unwrap());
    let runs: Vec<_> = runs.iter().take(expected.len()).collect();
    assert_eq!(runs, expected, "{source}");
}

#[test]
fn an_expression_has_an_explanation() {
    for (source, expected) in [
        ("* * * * *", "Every minute."),
        ("*/5 * * * *", "Every 5 minutes."),
        ("0 * * * *", "At minute 0 of every hour."),
        ("0,30 * * * *", "At the minutes 0 and 30 of every hour."),
        ("0 */2 * * *", "At minute 0 of every 2nd hour."),
        ("0 9 * * *", "At 09:00 every day."),
        ("0 9 * * 1-5", "At 09:00 from Monday to Friday."),
        ("30 6,18 * * *", "At 06:30 and 18:30 every day."),
        (
            "*/15 9-17 * * MON-FRI",
            "Every 15 minutes from 09:00 to 17:59 from Monday to Friday.",
        ),
        (
            "0 0 1,15 * *",
            "At 00:00 on the days 1 and 15 of the month.",
        ),
        (
            "0 0 1 1,7 *",
            "At 00:00 on day 1 of the month in January and July.",
        ),
        (
            "0 0 13 * 5",
            "At 00:00 on day 13 of the month or on Friday.",
        ),
        ("*/10 * * * * *", "Every 10 seconds."),
        ("30 0 9 * * *", "At 09:00:30 every day."),
        ("0 15 10 L * ?", "At 10:15 on the last day of the month."),
        (
            "0 15 10 L-3 * ?",
            "At 10:15 on the 3rd day before the last day of the month.",
        ),
        (
            "0 15 10 LW * ?",
            "At 10:15 on the last day from Monday to Friday of the month.",
        ),
        (
            "0 15 10 15W * ?",
            "At 10:15 on the day from Monday to Friday nearest to day 15 of the month.",
        ),
        (
            "0 15 10 ? * 6L",
            "At 10:15 on the last Friday of the month.",
        ),
        (
            "0 15 10 ? * 6#3 2027",
            "At 10:15 on the 3rd Friday of the month in 2027.",
        ),
        ("cron(0 10 * * ? *)", "At 10:00 every day."),
        (
            "cron(0 18 ? * MON-FRI *)",
            "At 18:00 from Monday to Friday.",
        ),
        ("rate(5 minutes)", "Every 5 minutes."),
        ("@daily", "At 00:00 every day."),
        ("@every 1h30m", "Every 1 hour 30 minutes."),
        ("@reboot", "Once after each start of the computer."),
    ] {
        assert_eq!(explain(source), expected, "{source}");
    }
}

#[test]
fn the_next_runs_follow_the_expression() {
    check_runs(
        "0 9 * * 1-5",
        &[
            "2027-01-01 09:00:00",
            "2027-01-04 09:00:00",
            "2027-01-05 09:00:00",
        ],
    );
    check_runs(
        "*/20 * * * *",
        &[
            "2026-12-31 10:20:00",
            "2026-12-31 10:40:00",
            "2026-12-31 11:00:00",
        ],
    );
    check_runs(
        "0 0 29 2 *",
        &["2028-02-29 00:00:00", "2032-02-29 00:00:00"],
    );
    check_runs(
        "0 0 31 * *",
        &[
            "2027-01-31 00:00:00",
            "2027-03-31 00:00:00",
            "2027-05-31 00:00:00",
        ],
    );
    check_runs(
        "*/30 * * * * *",
        &["2026-12-31 10:00:30", "2026-12-31 10:01:00"],
    );
    check_runs("0 0 * * 7", &["2027-01-03 00:00:00"]);
    check_runs("0 0 * * 0", &["2027-01-03 00:00:00"]);
    check_runs(
        "0 15 10 L * ?",
        &[
            "2026-12-31 10:15:00",
            "2027-01-31 10:15:00",
            "2027-02-28 10:15:00",
        ],
    );
    check_runs(
        "0 15 10 L-3 * ?",
        &["2027-01-28 10:15:00", "2027-02-25 10:15:00"],
    );
    check_runs(
        "0 15 10 ? * 6#3",
        &["2027-01-15 10:15:00", "2027-02-19 10:15:00"],
    );
    check_runs(
        "0 15 10 ? * FRIL",
        &["2027-01-29 10:15:00", "2027-02-26 10:15:00"],
    );
    check_runs(
        "0 15 10 LW * ?",
        &[
            "2026-12-31 10:15:00",
            "2027-01-29 10:15:00",
            "2027-02-26 10:15:00",
        ],
    );
    // 17 January 2027 is a Sunday, and 1 May 2027 is a Saturday.
    check_runs("0 15 10 17W * ?", &["2027-01-18 10:15:00"]);
    check_runs("0 15 10 1W 5 ?", &["2027-05-03 10:15:00"]);
    check_runs(
        "0 0 22-1 ? * FRI-MON",
        &[
            "2027-01-01 00:00:00",
            "2027-01-01 01:00:00",
            "2027-01-01 22:00:00",
        ],
    );
    check_runs(
        "rate(1 day)",
        &["2027-01-01 10:00:00", "2027-01-02 10:00:00"],
    );
    let report = read("*/5 * * * *").unwrap();
    assert_eq!(runs_of(&report).len(), 10);
    let Some(Part::Table(table)) = report.parts.get(1) else {
        panic!("{report:?}");
    };
    let row: Vec<_> = table.rows[1]
        .iter()
        .map(|cell| cell.text.as_str())
        .collect();
    assert_eq!(
        row,
        [
            "2026-12-31 10:10:00 +09:00",
            "Thursday",
            "in 10 minutes",
            "5 minutes"
        ]
    );
}

#[test]
fn two_kinds_of_days_have_a_caution() {
    let or = [
        "2027-01-01 00:00:00",
        "2027-01-08 00:00:00",
        "2027-01-13 00:00:00",
        "2027-01-15 00:00:00",
    ];
    check_runs("0 0 13 * 5", &or);
    assert!(cautions("0 0 13 * 5").contains("either"));
    // The manual: a field that starts with an asterisk must also match.
    check_runs(
        "0 0 */2 * 5",
        &[
            "2027-01-01 00:00:00",
            "2027-01-15 00:00:00",
            "2027-01-29 00:00:00",
        ],
    );
    assert!(cautions("0 0 */2 * 5").contains("Kubernetes"));
    assert_eq!(cautions("0 0 13 * *"), "");
}

#[test]
fn a_rare_or_missing_run_has_a_caution() {
    let never = read("0 0 30 2 *").unwrap();
    assert!(notes(&never)[1].contains("never"), "{never:?}");
    assert_eq!(runs_of(&never).len(), 0);
    assert!(cautions("0 0 1 1 ? 2020").contains("never"));
    assert!(cautions("0 0 31 * *").contains("day 31"));
    assert_eq!(cautions("0 0 31 1 *"), "");
    assert!(cautions("*/7 * * * *").contains("shorter"));
    assert_eq!(cautions("*/15 */6 * * *"), "");
}

/// The documentation of GitHub Actions says that a schedule runs in UTC.
#[test]
fn the_time_zone_of_a_server_can_be_different() {
    let expected = "The table uses the time zone of this Mac. The server decides the time zone \
                    of the job. GitHub Actions uses UTC.";
    let has_note = |input: Input| {
        let report = run(&TOOL, input).unwrap();
        notes(&report).contains(&expected)
    };
    let source = |text: &str| Input::new(READ).with("source", text);
    assert!(has_note(source("0 9 * * *")));
    assert!(has_note(source("@daily").with("zone", " ")));
    assert!(has_note(Input::new(BUILD)));
    assert!(!has_note(source("0 9 * * *").with("zone", "UTC")));
    for other in ["0 0 9 * * *", "cron(0 10 * * ? *)", "@reboot", "@every 1h"] {
        assert!(!has_note(source(other)), "{other}");
    }
}

#[test]
fn a_change_of_the_clocks_has_a_caution() {
    // The clocks skip 02:30 on 14 March 2027, and repeat 01:30 on 7 November 2027.
    let read = |source: &str| {
        let input = Input::new(READ).with("source", source);
        run(&TOOL, input.with("zone", "America/New_York")).unwrap()
    };
    let skipped = read("30 2 14 3 *");
    assert_eq!(runs_of(&skipped)[0], "2028-03-14 02:30:00");
    assert!(
        notes(&skipped)[1].contains("14 March 2027"),
        "{:?}",
        notes(&skipped)
    );
    let twice = read("30 1 7 11 *");
    assert_eq!(
        runs_of(&twice)[..2],
        ["2027-11-07 01:30:00", "2028-11-07 01:30:00"]
    );
    assert!(notes(&twice)[1].contains("twice"));
    // An hourly job runs in each hour of the day.
    let hourly = read("30 * 7 11 *");
    assert_eq!(
        runs_of(&hourly)[..4],
        [
            "2027-11-07 00:30:00",
            "2027-11-07 01:30:00",
            "2027-11-07 01:30:00",
            "2027-11-07 02:30:00"
        ]
    );
}

#[test]
fn a_wrong_expression_has_a_position() {
    let problem = |source: &str| {
        let problem = read(source).unwrap_err();
        assert_eq!(problem.field, Some("source"), "{source}");
        (problem.message, problem.place)
    };
    assert_eq!(
        problem("60 * * * *"),
        (
            "The minute 60 is not between 0 and 59.".to_owned(),
            Some(0..2)
        )
    );
    assert_eq!(problem(" 0 5-25 * * *").1, Some(5..7));
    assert_eq!(problem("0 0 * foo *").1, Some(6..9));
    assert_eq!(problem("0 0 * * 5-1").1, Some(8..11));
    assert_eq!(problem("*/0 * * * *").1, Some(2..3));
    assert_eq!(problem("0,,5 * * * *").0, "The minute has an empty part.");
    assert!(problem("* * *").0.contains("3 fields"));
    assert!(problem("0 0 L * *").0.contains("Quartz"));
    assert!(problem("0 0 0 * * ? * * *").0.contains("9 fields"));
    assert!(problem("0 0 0 1 * MON 2027").0.contains("question mark"));
    assert!(problem("cron(0 0 * * * *)").0.contains("question mark"));
    assert!(problem("rate(0 minutes)").0.contains('0'));
    assert!(problem(&"1,".repeat(6000)).0.contains("10,000"));
    assert!(problem("@fortnightly").0.contains("@fortnightly"));
}

#[test]
fn a_line_of_a_crontab_has_a_command() {
    let report = read("0 5 * * 1 /usr/local/bin/backup --all").unwrap();
    assert_eq!(report.fact("Command"), Some("/usr/local/bin/backup --all"));
    assert_eq!(report.fact("Format"), Some("Unix"));
    assert_eq!(explain("'0 5 * * 1'"), "At 05:00 on Monday.");
}

#[test]
fn the_user_can_build_an_expression() {
    let build = |every, dialect| {
        let input = Input::new(BUILD)
            .with_choice("every", every)
            .with_choice("dialect", dialect)
            .with("interval", 10)
            .with("hour", 9)
            .with("minute", 30)
            .with("day", 15)
            .with_choice("weekday", "friday");
        run(&TOOL, input).unwrap().first_text().to_owned()
    };
    assert_eq!(build("minutes", "unix"), "*/10 * * * *");
    assert_eq!(build("hour", "unix"), "30 * * * *");
    assert_eq!(build("day", "unix"), "30 9 * * *");
    assert_eq!(build("week", "unix"), "30 9 * * 5");
    assert_eq!(build("month", "unix"), "30 9 15 * *");
    assert_eq!(build("day", "seconds"), "0 30 9 * * *");
    assert_eq!(build("week", "quartz"), "0 30 9 ? * FRI");
    assert_eq!(build("month", "quartz"), "0 30 9 15 * ?");
    assert_eq!(build("week", "aws"), "cron(30 9 ? * FRI *)");
    // Each expression has a meaning in the mode for the explanation.
    for every in super::build::EVERY {
        for dialect in super::DIALECTS {
            for weekday in super::build::WEEKDAYS {
                let input = Input::new(BUILD)
                    .with_choice("every", every.id)
                    .with_choice("weekday", weekday.id)
                    .with_choice("dialect", dialect.id);
                let built = run(&TOOL, input).unwrap();
                let expected = read(built.first_text()).unwrap();
                assert_eq!(
                    runs_of(&built),
                    runs_of(&expected),
                    "{}",
                    built.first_text()
                );
                assert_eq!(runs_of(&built).len(), 10);
            }
        }
    }
}

#[test]
fn the_start_page_recognizes_expressions() {
    let recognize = |text: &str| {
        let recognition = TOOL.recognize(Clip::Text(text))?;
        Some((recognition.confidence, recognition.description))
    };
    let expected = "Cron expression, at 09:00 from Monday to Friday".to_owned();
    assert_eq!(
        recognize("0 9 * * 1-5"),
        Some((Confidence::Likely, expected))
    );
    assert_eq!(recognize("@daily").unwrap().0, Confidence::Certain);
    assert_eq!(recognize("0 0 12 * * ?").unwrap().0, Confidence::Likely);
    assert_eq!(recognize("rate(5 minutes)").unwrap().0, Confidence::Certain);
    for text in [
        "1 2 3",
        "a b c d e",
        "one two three four five",
        "99 9 * * *",
        "@someone",
        "0 9 * * 1 ls",
    ] {
        assert_eq!(recognize(text), None, "{text}");
    }
    testing::check(&[Box::new(TOOL)]);
}
