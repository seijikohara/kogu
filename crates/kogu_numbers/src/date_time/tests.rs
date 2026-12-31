//! The expected values are from `datetime` and `zoneinfo` of Python 3, except where a
//! comment names another source.

use kogu_tool::{
    Clip, Confidence, Input, Part, Problem, Report, Tool as _,
    testing::{self, run},
};

use super::{ADD, CONVERT, DIFFERENCE, DateTime, ZONES};
use crate::clock::Clock;

const TOOL: DateTime = DateTime {
    clock: Clock::fixed,
};

fn convert(source: &str) -> Result<Report, Problem> {
    run(&TOOL, Input::new(CONVERT).with("source", source))
}

fn local(source: &str) -> String {
    let report = convert(source).unwrap_or_else(|problem| panic!("{source}: {problem:?}"));
    report.fact("Local time").unwrap().to_owned()
}

fn notes(report: &Report) -> String {
    let notes = report.parts.iter().filter_map(|part| match part {
        Part::Note(note) => Some(note.text.as_str()),
        _ => None,
    });
    notes.collect::<Vec<_>>().join("\n")
}

#[test]
fn a_time_has_all_forms() {
    let report = convert("2026-12-31T10:00:00+09:00").unwrap();
    let fact = |name| report.fact(name).unwrap_or_else(|| panic!("{name}"));
    assert_eq!(fact("Local time"), "2026-12-31 10:00:00 +09:00");
    assert_eq!(fact("UTC"), "2026-12-31 01:00:00");
    assert_eq!(fact("From now"), "now");
    assert_eq!(fact("Unix seconds"), "1798678800");
    assert_eq!(fact("Unix milliseconds"), "1798678800000");
    assert_eq!(fact("Unix microseconds"), "1798678800000000");
    assert_eq!(fact("Unix nanoseconds"), "1798678800000000000");
    assert_eq!(fact("ISO 8601"), "2026-12-31T10:00:00+09:00");
    assert_eq!(fact("ISO 8601 in UTC"), "2026-12-31T01:00:00Z");
    assert_eq!(fact("RFC 2822"), "Thu, 31 Dec 2026 10:00:00 +0900");
    assert_eq!(fact("HTTP date"), "Thu, 31 Dec 2026 01:00:00 GMT");
    assert_eq!(fact("Weekday"), "Thursday");
    assert_eq!(fact("Day of the year"), "365");
    assert_eq!(fact("ISO week"), "2026-W53-4");
    assert_eq!(fact("Japanese era"), "令和8年12月31日");
}

#[test]
fn a_number_is_a_unix_time_in_a_unit_that_depends_on_its_length() {
    for source in [
        "1798678800",
        "1798678800000",
        "1798678800000000",
        "1798678800000000000",
        " 1798678800.0 ",
    ] {
        assert_eq!(local(source), "2026-12-31 10:00:00 +09:00", "{source}");
    }
    assert!(notes(&convert("1798678800000").unwrap()).contains("milliseconds"));
    assert!(notes(&convert("0").unwrap()).contains("in seconds"));
    assert_eq!(local("0"), "1970-01-01 09:00:00 +09:00");
    assert_eq!(local("-1"), "1970-01-01 08:59:59 +09:00");
    assert_eq!(local("-1.5"), "1970-01-01 08:59:58.5 +09:00");
    let report = convert("-1.5").unwrap();
    assert_eq!(report.fact("Unix seconds"), Some("-2"));
    assert_eq!(report.fact("Unix milliseconds"), Some("-1500"));
    // The digits are a date in ISO 8601, and a Unix time in August 1970.
    assert_eq!(local("20261231"), "2026-12-31 00:00:00 +09:00");
    assert_eq!(local("20261231100000"), "2026-12-31 10:00:00 +09:00");
    assert!(convert("99999999999999999999999999").is_err());
    assert!(convert("9999999999999999999").is_ok());
}

#[test]
fn a_text_can_have_many_forms() {
    for source in [
        "2026-12-31 10:00",
        "2026-12-31 10:00:00+09:00",
        "2026-12-31 10:00:00 +0900",
        "2026-12-31 10:00 JST",
        "2026-12-31 01:00:00 UTC",
        "2026-12-31T01:00:00.000Z",
        "2026-12-30 20:00 America/New_York",
        "2026-12-31T10:00[Asia/Tokyo]",
        "2026/12/31 10:00",
        "2026.12.31 10:00",
        "Dec 31, 2026 10:00",
        "December 31st, 2026 at 10am",
        "31 December 2026 10:00:00",
        "Thu, 31 Dec 2026 10:00:00 +0900",
        "Thu, 31 Dec 2026 01:00:00 GMT",
        "Thu Dec 31 10:00:00 JST 2026",
        "Thu Dec 31 2026 10:00:00 GMT+0900 (Japan Standard Time)",
        "31-Dec-2026 10:00",
        "令和8年12月31日 10時",
        "令和８年１２月３１日(木) 午前10時00分",
        "R8.12.31 10:00",
        "2026年12月31日 10:00",
        "now",
        "today 10:00",
        "in 0 hours",
    ] {
        assert_eq!(local(source), "2026-12-31 10:00:00 +09:00", "{source}");
    }
    assert_eq!(local("Dec 31, 2026"), "2026-12-31 00:00:00 +09:00");
    assert_eq!(local("2026-1-5"), "2026-01-05 00:00:00 +09:00");
    assert_eq!(local("2026-W53-4"), "2026-12-31 00:00:00 +09:00");
    assert_eq!(local("31 Dec 2026 12:30 am"), "2026-12-31 00:30:00 +09:00");
    assert_eq!(local("31 Dec 2026 12pm"), "2026-12-31 12:00:00 +09:00");
}

#[test]
fn a_time_can_depend_on_the_present_time() {
    assert_eq!(local("tomorrow"), "2027-01-01 00:00:00 +09:00");
    assert_eq!(local("Tomorrow 9am"), "2027-01-01 09:00:00 +09:00");
    assert_eq!(local("yesterday"), "2026-12-30 00:00:00 +09:00");
    assert_eq!(local("in 3 hours"), "2026-12-31 13:00:00 +09:00");
    assert_eq!(local("in an hour"), "2026-12-31 11:00:00 +09:00");
    assert_eq!(local("2 days ago"), "2026-12-29 10:00:00 +09:00");
    assert_eq!(local("1 month from now"), "2027-01-31 10:00:00 +09:00");
    let report = convert("3 days ago").unwrap();
    assert_eq!(report.fact("From now"), Some("3 days ago"));
}

#[test]
fn an_era_has_a_first_and_a_last_day() {
    let era = |source: &str| {
        convert(source)
            .unwrap()
            .fact("Japanese era")
            .map(str::to_owned)
    };
    assert_eq!(local("平成31年4月30日"), "2019-04-30 00:00:00 +09:00");
    assert_eq!(era("2019-04-30").unwrap(), "平成31年4月30日");
    assert_eq!(era("2019-05-01").unwrap(), "令和元年5月1日");
    assert_eq!(era("1989-01-07").unwrap(), "昭和64年1月7日");
    assert_eq!(era("1989-01-08").unwrap(), "平成元年1月8日");
    assert_eq!(era("1926-12-25").unwrap(), "昭和元年12月25日");
    assert_eq!(era("1912-07-29").unwrap(), "明治45年7月29日");
    assert_eq!(era("1872-12-31"), None);
    assert_eq!(local("令和元年5月1日"), "2019-05-01 00:00:00 +09:00");
    assert!(notes(&convert("平成35年1月1日").unwrap()).contains("令和5年"));
    assert!(notes(&convert("H1.1.1").unwrap()).contains("昭和64年"));
    assert!(convert("明治3年1月1日").is_err());
}

#[test]
fn a_change_of_the_clocks_is_a_caution() {
    let convert = |source: &str| {
        let input = Input::new(CONVERT).with("source", source);
        run(&TOOL, input.with("zone", "America/New_York")).unwrap()
    };
    let missing = convert("2026-03-08 02:30");
    assert_eq!(
        missing.fact("Local time"),
        Some("2026-03-08 03:30:00 -04:00")
    );
    assert!(notes(&missing).contains("does not exist"));
    let twice = convert("2026-11-01 01:30");
    assert_eq!(twice.fact("Unix seconds"), Some("1793511000"));
    assert!(notes(&twice).contains("-05:00"), "{}", notes(&twice));
    assert_eq!(
        convert("2026-11-01 01:30 -05:00").fact("Unix seconds"),
        Some("1793514600")
    );
    assert_eq!(notes(&convert("2026-06-01 02:30")), "");
}

#[test]
fn a_zone_has_a_name_a_city_or_an_offset() {
    let utc = |zone: &str| {
        let input = Input::new(CONVERT).with("source", "2026-12-31 10:00");
        let report = run(&TOOL, input.with("zone", zone));
        report.map(|report| report.fact("UTC").unwrap().to_owned())
    };
    assert_eq!(utc("").unwrap(), "2026-12-31 01:00:00");
    assert_eq!(utc("UTC").unwrap(), "2026-12-31 10:00:00");
    assert_eq!(utc("europe/berlin").unwrap(), "2026-12-31 09:00:00");
    assert_eq!(utc("New York").unwrap(), "2026-12-31 15:00:00");
    assert_eq!(utc("+05:30").unwrap(), "2026-12-31 04:30:00");
    assert_eq!(utc("UTC-3").unwrap(), "2026-12-31 13:00:00");
    let problem = utc("Atlantis").unwrap_err();
    assert_eq!(problem.field, Some("zone"));
    assert!(problem.message.contains("Atlantis"));
}

#[test]
fn a_wrong_time_has_a_reason() {
    let message = |source: &str| convert(source).unwrap_err().message;
    assert_eq!(message("2026-02-30"), "The date 2026-02-30 does not exist.");
    assert_eq!(
        message("令和8年2月30日"),
        "The date 2026-02-30 does not exist."
    );
    assert_eq!(
        message("2026-02-28 25:00"),
        "The time 25:00 does not exist."
    );
    assert!(message("2026-12-31T10:00+09:00[America/New_York]").contains("offset"));
    let problem = convert("12/31/2026").unwrap_err();
    assert!(problem.hint.contains("year"), "{problem:?}");
    let problem = convert(" soon").unwrap_err();
    assert_eq!((problem.field, problem.place), (Some("source"), Some(1..5)));
    let wrong_day = convert("Mon, 31 Dec 2026 10:00:00 +0900").unwrap();
    assert!(notes(&wrong_day).contains("Thursday"));
}

#[test]
fn a_difference_has_calendar_units_and_totals() {
    let difference = |start: &str, end: &str| {
        let input = Input::new(DIFFERENCE).with("source", start);
        run(&TOOL, input.with("end", end)).unwrap()
    };
    let report = difference("2026-01-31", "2026-12-31");
    assert_eq!(report.fact("Difference"), Some("11 months"));
    assert_eq!(report.fact("Days"), Some("334"));
    assert_eq!(report.fact("Hours"), Some("8016"));
    assert_eq!(report.fact("Minutes"), Some("480960"));
    assert_eq!(report.fact("Seconds"), Some("28857600"));
    assert_eq!(report.fact("Weekdays"), Some("238"));
    let report = difference("1970-01-01", "2100-01-01");
    assert_eq!(report.fact("Days"), Some("47482"));
    assert_eq!(report.fact("Weekdays"), Some("33916"));
    let report = difference("2026-12-31 10:00", "2026-12-30 08:30:15");
    assert_eq!(
        report.fact("Difference"),
        Some("1 day 1 hour 29 minutes 45 seconds")
    );
    assert!(notes(&report).contains("before"));
    let report = difference("2026-12-31", "2026-12-31");
    assert_eq!(report.fact("Difference"), Some("0 seconds"));
    assert_eq!(report.fact("Weekdays"), Some("0"));
    let report = difference("2026-12-31 00:00", "2026-12-31 12:00");
    assert_eq!(report.fact("Days"), Some("0.5"));
}

#[test]
fn a_duration_changes_a_time() {
    let add = |source: &str, amount: &str| {
        let input = Input::new(ADD).with("source", source);
        run(&TOOL, input.with("amount", amount))
    };
    let local = |source: &str, amount: &str| {
        let report = add(source, amount).unwrap();
        report.fact("Local time").unwrap().to_owned()
    };
    let start = "2026-12-31 10:00";
    assert_eq!(local(start, "2 weeks 3 days"), "2027-01-17 10:00:00 +09:00");
    assert_eq!(local(start, "-90 minutes"), "2026-12-31 08:30:00 +09:00");
    assert_eq!(local(start, "P1M"), "2027-01-31 10:00:00 +09:00");
    assert_eq!(local(start, "1h30m"), "2026-12-31 11:30:00 +09:00");
    assert_eq!(
        local(start, "2 hours and 5 minutes"),
        "2026-12-31 12:05:00 +09:00"
    );
    let report = add("2026-01-31", "1 month").unwrap();
    assert_eq!(
        report.fact("Local time"),
        Some("2026-02-28 00:00:00 +09:00")
    );
    assert!(notes(&report).contains("last day"));
    let problem = add(start, "soon").unwrap_err();
    assert_eq!(problem.field, Some("amount"));
    assert_eq!(add(start, "19000 years").unwrap_err().field, Some("amount"));
}

#[test]
fn a_duration_can_end_at_a_change_of_the_clocks() {
    let add = |source: &str, amount: &str| {
        let input = Input::new(ADD).with("source", source);
        let input = input.with("zone", "America/New_York");
        run(&TOOL, input.with("amount", amount)).unwrap()
    };
    let skipped = add("2026-03-07 02:30", "1 day");
    assert_eq!(
        skipped.fact("Local time"),
        Some("2026-03-08 03:30:00 -04:00")
    );
    let expected = "02:30:00 does not exist on 8 March 2026 in America/New_York, because the \
                    clocks move forward. The calculation uses 03:30:00.";
    assert_eq!(notes(&skipped), expected);
    let later = add("2026-03-07 02:30", "1 day 3 hours");
    assert_eq!(later.fact("Local time"), Some("2026-03-08 06:30:00 -04:00"));
    assert_eq!(notes(&later), expected);
    let twice = add("2026-10-31 01:30", "1 day");
    assert_eq!(twice.fact("Unix seconds"), Some("1793511000"));
    assert_eq!(
        notes(&twice),
        "01:30:00 occurs twice on 1 November 2026 in America/New_York, because the clocks move \
         back. The result is the first one, with the offset -04:00."
    );
    let second = add("2026-11-01 00:30", "2 hours");
    assert_eq!(second.fact("Unix seconds"), Some("1793514600"));
    let note = "The result is the second one, with the offset -05:00.";
    assert!(notes(&second).ends_with(note), "{}", notes(&second));
    assert_eq!(notes(&add("2026-06-01 02:30", "1 day")), "");
    // A text such as `in 3 days` also adds a duration.
    let input = Input::new(CONVERT).with("source", "in 7468 hours");
    let report = run(&TOOL, input.with("zone", "America/New_York")).unwrap();
    assert_eq!(
        report.fact("Local time"),
        Some("2027-11-07 01:00:00 -04:00")
    );
    assert!(notes(&report).contains("occurs twice"));
}

/// The times are from section 5.8 of RFC 3339. Python calculates the Unix time of the
/// second before.
#[test]
fn a_leap_second_has_a_note() {
    for source in [
        "1990-12-31T23:59:60Z",
        "1990-12-31T15:59:60-08:00",
        "1990-12-31 23:59:60 UTC",
        "19901231T235960Z",
        "Mon, 31 Dec 1990 23:59:60 GMT",
        "1991年1月1日 8時59分60秒",
        "19910101085960",
    ] {
        let report = convert(source).unwrap_or_else(|problem| panic!("{source}: {problem:?}"));
        assert_eq!(report.fact("Unix seconds"), Some("662687999"), "{source}");
        let expected = "The second 60 is a leap second. Unix time has no leap seconds, so the \
                        result uses the second 59.";
        assert!(notes(&report).contains(expected), "{source}");
    }
    let input = Input::new(DIFFERENCE).with("source", "1990-12-31T23:59:60Z");
    let report = run(&TOOL, input.with("end", "1991-01-01T00:00:00Z")).unwrap();
    assert!(notes(&report).contains("leap second"));
    for source in ["1990-12-31T23:59:59Z", "1990-12-31T23:59:06Z", "1960-01-01"] {
        assert!(
            !notes(&convert(source).unwrap()).contains("leap"),
            "{source}"
        );
    }
    for source in [
        "1990-12-31 24:59:60",
        "1990-12-31 23:60:60",
        "1990-12-31 23:59:61",
    ] {
        assert!(convert(source).is_err(), "{source}");
    }
}

#[test]
fn a_table_compares_time_zones() {
    let zones = |zones: &str| {
        let input = Input::new(ZONES).with("source", "2026-12-31 10:00");
        run(&TOOL, input.with("zones", zones))
    };
    let rows = |report: &Report| -> Vec<Vec<String>> {
        let Some(Part::Table(table)) = report.parts.last() else {
            panic!("{report:?}");
        };
        let rows = table.rows.iter();
        rows.map(|row| row.iter().map(|cell| cell.text.clone()).collect())
            .collect()
    };
    let all = rows(&zones("").unwrap());
    assert_eq!(all.len(), 8);
    assert_eq!(
        all[0],
        [
            "America/Los_Angeles",
            "2026-12-30 17:00:00",
            "Wednesday",
            "-08:00",
            "-17:00"
        ]
    );
    assert_eq!(
        all[4][1..],
        ["2026-12-31 06:30:00", "Thursday", "+05:30", "-03:30"]
    );
    // The mark is at the start of some files.
    let marked = rows(&zones("\u{feff}UTC\nSydney").unwrap());
    assert_eq!(marked.len(), 2);
    let some = rows(&zones("Sydney\r\n\r\nUTC\n").unwrap());
    assert_eq!(some.len(), 2);
    assert_eq!(some[0][4], "+02:00");
    let problem = zones("UTC\n Atlantis").unwrap_err();
    assert_eq!((problem.field, problem.place), (Some("zones"), Some(5..13)));
}

#[test]
fn the_start_page_recognizes_times() {
    let recognize = |text: &str| {
        let recognition = TOOL.recognize(Clip::Text(text))?;
        Some((recognition.confidence, recognition.description))
    };
    assert_eq!(
        recognize("1798678800"),
        Some((
            Confidence::Possible,
            "Unix time in seconds, 31 December 2026".to_owned()
        ))
    );
    assert_eq!(
        recognize("1798678800000").unwrap().1,
        "Unix time in milliseconds, 31 December 2026"
    );
    for text in [
        "0",
        "4102444800",
        "17986788000",
        "2026-12-31",
        "1.2.3",
        "Dec 31, 2026",
    ] {
        assert_eq!(recognize(text), None, "{text}");
    }
    let (confidence, description) = recognize("2026-12-31T10:00:00+09:00").unwrap();
    assert_eq!(confidence, Confidence::Likely);
    assert_eq!(description, "Date and time, 31 December 2026");
    assert!(recognize("2026-12-31 10:00").is_some());
    assert_eq!(recognize("2026-12-31T10:00:00 text"), None);
    testing::check(&[Box::new(TOOL)]);
}
