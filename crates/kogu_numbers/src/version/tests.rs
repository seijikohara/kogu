//! The expected results are from the package `semver` of npm, from the documentation of
//! Cargo, and from section 11 of SemVer 2.0.0.

use kogu_tool::{
    Clip, Confidence, Input, Part, Problem, Report, Tool as _,
    testing::{self, run},
};

use super::{COMPARE, RANGE, READ, SORT, Version};

fn read(source: &str) -> Result<Report, Problem> {
    run(&Version, Input::new(READ).with("source", source))
}

fn notes(report: &Report) -> String {
    let notes = report.parts.iter().filter_map(|part| match part {
        Part::Note(note) => Some(note.text.as_str()),
        _ => None,
    });
    notes.collect::<Vec<_>>().join("\n")
}

fn rows(report: &Report) -> Vec<Vec<String>> {
    let table = report.parts.iter().find_map(|part| match part {
        Part::Table(table) => Some(table),
        _ => None,
    });
    let rows = table.map(|table| table.rows.as_slice()).unwrap_or_default();
    rows.iter()
        .map(|row| row.iter().map(|cell| cell.text.clone()).collect())
        .collect()
}

#[test]
fn a_version_has_parts_and_next_versions() {
    let report = read("v1.2.3-rc.1+build.456").unwrap();
    assert_eq!(report.fact("Major"), Some("1"));
    assert_eq!(report.fact("Minor"), Some("2"));
    assert_eq!(report.fact("Patch"), Some("3"));
    assert_eq!(report.fact("Pre-release"), Some("rc.1"));
    assert_eq!(report.fact("Build"), Some("build.456"));
    assert!(notes(&report).contains("pre-release of 1.2.3"));
    let next = |source: &str| {
        let report = read(source).unwrap();
        ["Next major", "Next minor", "Next patch", "Next pre-release"]
            .map(|name| report.fact(name).unwrap_or("-").to_owned())
    };
    assert_eq!(
        next("1.2.3-rc.1"),
        ["2.0.0", "1.3.0", "1.2.3", "1.2.3-rc.2"]
    );
    assert_eq!(next("1.2.3"), ["2.0.0", "1.3.0", "1.2.4", "-"]);
    assert_eq!(
        next("2.0.0-rc.1"),
        ["2.0.0", "2.0.0", "2.0.0", "2.0.0-rc.2"]
    );
    assert_eq!(
        next("1.3.0-rc.1"),
        ["2.0.0", "1.3.0", "1.3.0", "1.3.0-rc.2"]
    );
    assert_eq!(next("1.0.0-beta")[3], "1.0.0-beta.0");
    let largest = u64::MAX;
    assert_eq!(next(&format!("{largest}.0.0"))[0], "-");
}

#[test]
fn a_date_as_a_version_has_a_note() {
    let report = read("2026.12.31-1").unwrap();
    assert!(notes(&report).contains("before 2026.12.31"), "{report:?}");
    assert!(!notes(&read("2026.12.31").unwrap()).contains("before"));
    assert!(!notes(&read("1.12.31-1").unwrap()).contains("date"));
}

#[test]
fn a_wrong_version_has_a_position() {
    let problem = |source: &str| {
        let problem = read(source).unwrap_err();
        assert_eq!(problem.field, Some("source"), "{source}");
        (problem.message, problem.place)
    };
    assert_eq!(
        problem("1.2"),
        (
            "The version has 2 numbers, and SemVer needs 3.".to_owned(),
            Some(0..3)
        )
    );
    assert_eq!(
        problem(" v2026.01.05"),
        ("The number 01 starts with a zero.".to_owned(), Some(7..9))
    );
    assert_eq!(problem("1.x.3").1, Some(2..3));
    assert_eq!(problem("1..3").1, Some(2..2));
    assert_eq!(problem("1.2.3-").0, "The pre-release has an empty part.");
    assert_eq!(problem("1.2.3-rc.01").1, Some(9..11));
    assert_eq!(problem("1.2.3-rc_1").1, Some(6..10));
    assert_eq!(problem("1.2.3+a..b").0, "The build has an empty part.");
    assert_eq!(problem("99999999999999999999.0.0").1, Some(0..20));
    assert!(read("1.2.3+001").is_ok());
    problem("値");
}

#[test]
fn two_versions_have_an_order() {
    let compare = |source: &str, other: &str| {
        let input = Input::new(COMPARE).with("source", source);
        run(&Version, input.with("other", other)).unwrap()
    };
    let facts = |source: &str, other: &str| {
        let report = compare(source, other);
        ["Order", "Change", "Breaking changes"].map(|name| report.fact(name).unwrap().to_owned())
    };
    assert_eq!(
        facts("1.2.3", "2.0.0"),
        ["1.2.3 < 2.0.0", "Major", "Possible"]
    );
    assert_eq!(
        facts("1.3.0", "1.2.9"),
        ["1.3.0 > 1.2.9", "Minor", "Not expected"]
    );
    assert_eq!(
        facts("1.2.3", "1.2.4"),
        ["1.2.3 < 1.2.4", "Patch", "Not expected"]
    );
    assert_eq!(
        facts("0.2.3", "0.3.0"),
        ["0.2.3 < 0.3.0", "Minor", "Possible"]
    );
    assert_eq!(
        facts("0.2.3", "0.2.4"),
        ["0.2.3 < 0.2.4", "Patch", "Not expected"]
    );
    assert_eq!(
        facts("0.0.3", "0.0.4"),
        ["0.0.3 < 0.0.4", "Patch", "Possible"]
    );
    assert_eq!(
        facts("1.0.0-rc.1", "1.0.0"),
        ["1.0.0-rc.1 < 1.0.0", "Pre-release", "Possible"]
    );
    let equal = compare("1.0.0+a", "v1.0.0+b");
    assert_eq!(equal.fact("Order"), Some("1.0.0+a = 1.0.0+b"));
    assert_eq!(equal.fact("Change"), Some("Build"));
    assert_eq!(compare("1.0.0", "1.0.0").fact("Change"), Some("None"));
    let input = Input::new(COMPARE)
        .with("source", "1.0.0")
        .with("other", "1");
    assert_eq!(run(&Version, input).unwrap_err().field, Some("other"));
}

const VERSIONS: &str = "1.2.3\n1.2.9\n1.3.0\n2.0.0\n2.0.0-beta.1\n1.2.4-rc.1\n1.2.3-rc.2\n0.2.5\n\
                        0.3.0\n0.0.3\n3.1.4";

fn matches(range: &str, dialect: &'static str) -> String {
    let input = Input::new(RANGE)
        .with("range", range)
        .with_choice("dialect", dialect);
    let report = run(&Version, input.with("versions", VERSIONS)).unwrap();
    let rows = rows(&report);
    assert_eq!(rows.len(), 11);
    let matches = rows.iter().filter(|row| row[1] == "Yes");
    matches
        .map(|row| row[0].as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn a_range_of_npm_selects_versions() {
    for (range, expected) in [
        ("^1.2.3", "1.2.3 1.2.9 1.3.0"),
        ("~1.2.3", "1.2.3 1.2.9"),
        ("1.x || >=3", "1.2.3 1.2.9 1.3.0 3.1.4"),
        ("1.2.3 - 2.0.0", "1.2.3 1.2.9 1.3.0 2.0.0"),
        ("^0.2.3", "0.2.5"),
        ("^0.0.3", "0.0.3"),
        ("*", "1.2.3 1.2.9 1.3.0 2.0.0 0.2.5 0.3.0 0.0.3 3.1.4"),
        (">1.2.3-rc.1", "1.2.3 1.2.9 1.3.0 2.0.0 1.2.3-rc.2 3.1.4"),
        ("^1.2.4-rc.0", "1.2.9 1.3.0 1.2.4-rc.1"),
        ("1.2", "1.2.3 1.2.9"),
        (">=1.2.3 <2", "1.2.3 1.2.9 1.3.0"),
    ] {
        assert_eq!(matches(range, "npm"), expected, "{range}");
    }
    let input = Input::new(RANGE).with("range", "^1.2.3");
    let report = run(
        &Version,
        input.with("versions", "1.2.4-rc.1\r\n\r\nv1.4.0\nlatest\n"),
    )
    .unwrap();
    assert_eq!(report.fact("Meaning"), Some(">=1.2.3 <2.0.0-0"));
    assert_eq!(report.fact("Highest match"), Some("1.4.0"));
    let rows = rows(&report);
    assert_eq!(rows.len(), 3);
    assert!(rows[0][1].contains("pre-release"));
    assert!(rows[2][1].contains("Not a version"));
    let input = Input::new(RANGE).with("range", " latest");
    let problem = run(&Version, input.with("versions", "1.0.0")).unwrap_err();
    assert_eq!((problem.field, problem.place), (Some("range"), Some(1..7)));
}

/// The expected results are the output of `satisfies` in the package `semver` 7.8.6 of npm.
#[test]
fn a_range_of_npm_can_have_unusual_forms() {
    let all = "1.2.3 1.2.9 1.3.0 2.0.0 0.2.5 0.3.0 0.0.3 3.1.4";
    let first = "1.2.3 1.2.9 1.3.0";
    for (range, expected) in [
        (">*", ""),
        ("<*", ""),
        ("<x", ""),
        ("1.x >*", ""),
        (">* || 1.x", first),
        (">1 <1", ""),
        ("2.0.0 - 1.0.0", ""),
        ("2.0.0 - 1.0.0 || 1", first),
        ("=*", all),
        (">=*", all),
        ("^1.0.0 || =*", all),
        ("^1.0.0 ||", all),
        ("||", all),
        ("2.0.0-beta.1 || *", all),
        ("2.0.0-beta.1 || >=0.0.0", all),
        ("^*", all),
        ("* 1.x", first),
        ("v1", first),
        ("=v1.2.3", "1.2.3"),
        ("=1.x", first),
        ("> v1.2.9", "1.3.0 2.0.0 3.1.4"),
        ("> =2 <3.1", "2.0.0"),
        (">= 1.2.9 < 2", "1.2.9 1.3.0"),
        ("~>1.2", "1.2.3 1.2.9"),
        ("~ > 1.2", "1.2.3 1.2.9"),
        ("^ 1.2.9", "1.2.9 1.3.0"),
        ("^=v1.2.9", "1.2.9 1.3.0"),
        ("v1.2.9 - v2", "1.2.9 1.3.0 2.0.0"),
        ("* - 1", "1.2.3 1.2.9 1.3.0 0.2.5 0.3.0 0.0.3"),
        ("1.2.3+build.1", "1.2.3"),
        ("1.2.x-rc.1", "1.2.3 1.2.9"),
        ("1||2", "1.2.3 1.2.9 1.3.0 2.0.0"),
        ("x.1 - 1.x.3", "1.2.3 1.2.9 1.3.0 0.2.5 0.3.0 0.0.3"),
    ] {
        assert_eq!(matches(range, "npm"), expected, "{range}");
    }
    let input = Input::new(RANGE)
        .with("range", ">*")
        .with("versions", "1.0.0");
    let report = run(&Version, input).unwrap();
    assert_eq!(report.fact("Meaning"), Some("No version"));
}

/// The function `validRange` of npm returns `null` for each range.
#[test]
fn a_range_of_npm_has_no_unread_part() {
    let problem = |range: &str| {
        let input = Input::new(RANGE)
            .with("range", range)
            .with("versions", "0.5.0");
        let result = run(&Version, input);
        let problem = result.map(|_| range.to_owned()).unwrap_err();
        assert_eq!(problem.field, Some("range"), "{range}");
        assert!(!problem.hint.is_empty(), "{range}");
        problem
    };
    let comma = problem(">=1.2.3, <2");
    assert_eq!(comma.place, Some(7..8));
    assert_eq!(
        comma.hint,
        "npm separates the conditions with spaces. Cargo uses commas."
    );
    for (range, place) in [
        ("^1.0.0 || foo", 10..13),
        ("^1.0.0 foo", 7..10),
        ("foo ^1.0.0", 0..3),
        ("^1.0.0  ||  1.2.3.4", 12..19),
        ("1 | 2", 2..3),
        ("01.2.3", 0..6),
        ("1.2.3-01", 0..8),
        ("1.2.3-", 0..6),
        ("1.2-rc", 0..6),
        ("1.2.3beta", 0..9),
        ("1.x.3", 0..5),
        ("x.1", 0..3),
        ("==1.2.3", 0..7),
        ("=>1.2", 0..5),
        ("^>1", 0..3),
        ("1 -2", 2..4),
        ("^", 0..1),
        (">1 >", 3..4),
        ("> v 1.2.3", 0..3),
        ("V1.2.3", 0..6),
        ("\u{3000}1.0.0 値", 9..12),
        (">1 - 2", 0..6),
        ("1 || 1 - 2 - 3", 5..14),
        ("1 - 2 <3", 0..8),
        ("99999999999999999999.0.0", 0..24),
        ("1 ^9007199254740991.0.0", 2..23),
    ] {
        assert_eq!(problem(range).place, Some(place), "{range}");
    }
}

#[test]
fn a_range_of_cargo_selects_versions() {
    for (range, expected) in [
        ("1.2.3", "1.2.3 1.2.9 1.3.0"),
        ("^0.2.3", "0.2.5"),
        ("~1.2", "1.2.3 1.2.9"),
        ("1.2.*", "1.2.3 1.2.9"),
        (">=1.2.4, <2.0.0", "1.2.9 1.3.0"),
        ("=1.3.0", "1.3.0"),
    ] {
        assert_eq!(matches(range, "cargo"), expected, "{range}");
    }
    let input = Input::new(RANGE)
        .with("range", "1.x || 2")
        .with_choice("dialect", "cargo");
    let problem = run(&Version, input.with("versions", "1.0.0")).unwrap_err();
    assert!(problem.message.contains("Cargo"));
}

#[test]
fn a_list_has_the_order_of_the_precedence() {
    // The order is in section 11 of the specification.
    let sorted = "1.0.0-alpha\n1.0.0-alpha.1\n1.0.0-alpha.beta\n1.0.0-beta\n1.0.0-beta.2\n\
                  1.0.0-beta.11\n1.0.0-rc.1\n1.0.0";
    let mixed: Vec<_> = sorted.lines().rev().collect();
    let input = Input::new(SORT).with("versions", mixed.join("\r\n"));
    let report = run(&Version, input.clone()).unwrap();
    assert_eq!(report.first_text(), sorted);
    let report = run(&Version, input.with_choice("order", "descending")).unwrap();
    assert_eq!(report.first_text(), mixed.join("\n"));
    let input = Input::new(SORT).with("versions", "v2.0.0\n\nlatest\n10.0.0\n9.0.0-1\n2026.01.05");
    let report = run(&Version, input).unwrap();
    assert_eq!(report.first_text(), "v2.0.0\n9.0.0-1\n10.0.0");
    let unread = rows(&report);
    assert_eq!(unread.len(), 2);
    assert_eq!(unread[0][..2], ["3", "latest"]);
    assert_eq!(unread[1][2], "The number 01 starts with a zero.");
}

#[test]
fn a_mark_at_the_start_of_a_list_is_no_part_of_a_version() {
    let list = "\u{feff}1.10.0\r\n1.9.0";
    let report = run(&Version, Input::new(SORT).with("versions", list)).unwrap();
    assert_eq!(report.first_text(), "1.9.0\n1.10.0");
    let input = Input::new(RANGE).with("range", "^1.10.0");
    let report = run(&Version, input.with("versions", list)).unwrap();
    assert_eq!(report.fact("Highest match"), Some("1.10.0"));
}

#[test]
fn the_start_page_recognizes_versions() {
    let recognize = |text: &str| {
        let recognition = Version.recognize(Clip::Text(text))?;
        Some((recognition.confidence, recognition.description))
    };
    let expected = |text: &str| Some((Confidence::Possible, text.to_owned()));
    assert_eq!(recognize("1.2.3"), expected("Version 1.2.3"));
    assert_eq!(
        recognize("v1.2.3-rc.1"),
        expected("Version 1.2.3-rc.1, a pre-release")
    );
    for text in ["1.2", "1.2.3.4", "192.0.2.1", "1.2.3\n1.2.4", "a.b.c"] {
        assert_eq!(recognize(text), None, "{text}");
    }
    testing::check(&[Box::new(Version)]);
}
