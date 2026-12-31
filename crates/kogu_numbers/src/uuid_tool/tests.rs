//! The values are the test vectors in the appendix of RFC 9562, the example in the
//! specification of ULID, and results of the module `uuid` of Python 3.

use std::collections::BTreeSet;

use kogu_tool::{
    Clip, Confidence, Input, Part, Problem, Report, Tone, Tool as _, Trigger,
    testing::{self, run},
};
use uuid::Uuid;

use super::{CREATE, READ, UuidTool};
use crate::clock::Clock;

const TOOL: UuidTool = UuidTool {
    clock: Clock::fixed,
};
const V1: &str = "C232AB00-9414-11EC-B3C8-9F6BDECED846";
const V4: &str = "919108f7-52d1-4320-9bac-f847db4148a8";
const V6: &str = "1EC9414C-232A-6B00-B3C8-9F6BDECED846";
const V7: &str = "017F22E2-79B0-7CC3-98C4-DC0C0C07398F";
const ULID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";

fn create(kind: &'static str) -> Input {
    Input::new(CREATE).with_choice("kind", kind)
}

fn lines(input: Input) -> Vec<String> {
    let report = run(&TOOL, input).unwrap();
    report.first_text().lines().map(str::to_owned).collect()
}

fn read(source: &str) -> Result<Report, Problem> {
    run(&TOOL, Input::new(READ).with("source", source))
}

#[test]
fn a_list_contains_different_values() {
    for (kind, version) in [("v7", 7), ("v4", 4), ("v1", 1)] {
        assert_eq!(lines(create(kind)).len(), 5);
        let values = lines(create(kind).with("amount", 1000));
        let parsed: Vec<_> = values
            .iter()
            .map(|value| Uuid::parse_str(value).unwrap())
            .collect();
        assert_eq!(parsed.iter().collect::<BTreeSet<_>>().len(), 1000, "{kind}");
        assert!(
            parsed
                .iter()
                .all(|value| value.get_version_num() == version)
        );
        if version == 7 {
            assert!(parsed.is_sorted(), "a later value is larger");
            assert!(
                parsed
                    .iter()
                    .all(|value| value.as_u128() >> 80 == 1_798_678_800_000)
            );
        }
        if version == 1 {
            // The first bit of a random node is set, so it is no address of a network card.
            assert!(parsed.iter().all(|value| value.as_bytes()[10] & 1 == 1));
        }
    }
    let values = lines(create("ulid").with("amount", 1000));
    assert_eq!(values.iter().collect::<BTreeSet<_>>().len(), 1000);
    assert!(values.is_sorted() && values.iter().all(|value| value.len() == 26));
    let report = read(&values[0]).unwrap();
    assert_eq!(report.fact("Time in UTC"), Some("2026-12-31 01:00:00"));
}

#[test]
fn a_nano_id_has_a_length() {
    let values = lines(create("nano"));
    let is_known = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    assert!(
        values
            .iter()
            .all(|value| value.len() == 21 && value.chars().all(is_known))
    );
    assert_eq!(lines(create("nano").with("length", 64))[0].len(), 64);
    let values = lines(create("nano").with("amount", 1000)).concat();
    // Each of the 64 characters occurs in 21,000 random characters.
    assert_eq!(values.chars().collect::<BTreeSet<_>>().len(), 64);
}

#[test]
fn a_name_always_creates_the_same_value() {
    let named = |namespace: &str, name: &str| {
        let input = create("v5").with("namespace", namespace);
        run(&TOOL, input.with("name", name))
    };
    let value =
        |namespace: &str, name: &str| named(namespace, name).unwrap().first_text().to_owned();
    let dns = "2ed6657d-e927-568b-95e1-2665a8aea6a2";
    assert_eq!(value("DNS", "www.example.com"), dns);
    assert_eq!(value("", "www.example.com"), dns);
    assert_eq!(
        value("url", "https://example.com/"),
        "dd2c1780-811a-5296-81c5-178a0ef488bc"
    );
    assert_eq!(value(V4, "値"), "5e5fb709-f0da-5f57-a3b7-007994655d02");
    assert_eq!(named("shop", "a").unwrap_err().field, Some("namespace"));
}

#[test]
fn a_value_has_a_form() {
    let form = |form| lines(create("v4").with_choice("form", form))[0].clone();
    let upper = form("upper");
    assert_eq!(upper, upper.to_uppercase());
    assert_eq!(upper.len(), 36);
    let simple = form("simple");
    assert!(simple.len() == 32 && !simple.contains('-'));
    let braced = form("braced");
    assert!(braced.starts_with('{') && braced.ends_with('}') && braced.len() == 38);
}

#[test]
fn a_new_list_needs_a_click() {
    assert_eq!(
        TOOL.trigger(&create("v7")),
        Trigger::Again { label: "Generate" }
    );
    assert_eq!(TOOL.trigger(&create("v5")), Trigger::Live);
    assert_eq!(TOOL.trigger(&Input::new(READ)), Trigger::Live);
}

#[test]
fn a_value_has_a_kind_and_a_time() {
    for source in [V1, V6, V7] {
        let report = read(source).unwrap();
        assert_eq!(
            report.fact("Time"),
            Some("2022-02-23 04:22:22 +09:00"),
            "{source}"
        );
        assert_eq!(report.fact("Time in UTC"), Some("2022-02-22 19:22:22"));
        assert_eq!(report.fact("Variant"), Some("RFC 9562"));
    }
    let report = read(V1).unwrap();
    assert_eq!(report.fact("Kind"), Some("UUID version 1"));
    assert_eq!(report.fact("Clock sequence"), Some("13256"));
    assert_eq!(report.fact("Node"), Some("9f:6b:de:ce:d8:46"));
    assert_eq!(
        report.fact("Standard form"),
        Some(V1.to_lowercase().as_str())
    );
    for source in [
        V4,
        &V4.replace('-', ""),
        &format!("{{{V4}}}"),
        &format!("urn:uuid:{V4}"),
    ] {
        let report = read(source).unwrap();
        assert_eq!(report.fact("Kind"), Some("UUID version 4"), "{source}");
        assert_eq!(report.fact("Time"), None);
        assert_eq!(report.fact("Standard form"), Some(V4));
    }
    let kind = |source: &str| read(source).unwrap().fact("Kind").unwrap().to_owned();
    assert_eq!(kind("00000000-0000-0000-0000-000000000000"), "Nil UUID");
    assert_eq!(kind("ffffffff-ffff-ffff-ffff-ffffffffffff"), "Max UUID");
    assert_eq!(
        kind("2489E9AD-2EE2-8E00-8EC9-32D5F69181C0"),
        "UUID version 8"
    );
    assert_eq!(
        kind("5df41881-3aed-3515-88a7-2f4a814cf09e"),
        "UUID version 3"
    );
    assert!(kind("5df41881-3aed-f515-88a7-2f4a814cf09e").contains("unknown version 15"));
    let microsoft = read("5df41881-3aed-3515-c8a7-2f4a814cf09e").unwrap();
    assert_eq!(microsoft.fact("Variant"), Some("Microsoft"));
}

#[test]
fn a_ulid_has_a_time() {
    for source in [ULID, &ULID.to_lowercase()] {
        let report = read(source).unwrap();
        assert_eq!(report.fact("Kind"), Some("ULID"));
        assert_eq!(report.fact("Time in UTC"), Some("2016-07-30 23:54:10.259"));
        assert_eq!(
            report.fact("As a UUID"),
            Some("01563e3a-b5d3-d676-4c61-efb99302bd5b")
        );
    }
    // The largest ULID is `7ZZZZZZZZZZZZZZZZZZZZZZZZZ`.
    assert!(read("80000000000000000000000000").is_err());
    let nano = read("V1StGXR8_Z5jdHi6B-myT").unwrap();
    assert!(nano.fact("Kind").unwrap().contains("Nano ID"));
}

#[test]
fn a_list_is_a_table() {
    let report = read(&format!("{V7}\r\n\r\n  \"{V1}\",\n{ULID}\nhello\n")).unwrap();
    let Some(Part::Table(table)) = report.parts.last() else {
        panic!("{report:?}");
    };
    assert_eq!(table.rows.len(), 4);
    let row = |index: usize| -> Vec<&str> {
        table.rows[index]
            .iter()
            .map(|cell| cell.text.as_str())
            .collect()
    };
    assert_eq!(
        row(1),
        [
            V1,
            "UUID version 1",
            "2022-02-23 04:22:22 +09:00",
            "2022-02-22 19:22:22",
            "13256",
            "RFC 9562"
        ]
    );
    assert_eq!(row(2)[1], "ULID");
    assert_eq!(table.rows[3][1].tone, Tone::Caution);
    let problem = read(" hello").unwrap_err();
    assert_eq!((problem.field, problem.place), (Some("source"), Some(1..6)));
    assert!(read(" \n").is_err());
}

#[test]
fn the_start_page_recognizes_identifiers() {
    let recognize = |text: &str| {
        let recognition = TOOL.recognize(Clip::Text(text))?;
        Some((recognition.confidence, recognition.description))
    };
    let expected = |confidence, text: &str| Some((confidence, text.to_owned()));
    assert_eq!(
        recognize(V4),
        expected(Confidence::Certain, "UUID version 4")
    );
    assert_eq!(
        recognize(V7),
        expected(Confidence::Certain, "UUID version 7, 23 February 2022")
    );
    assert_eq!(
        recognize(ULID),
        expected(Confidence::Likely, "ULID, 31 July 2016")
    );
    // A checksum has the same characters as a UUID without hyphens.
    assert_eq!(
        recognize(&V4.replace('-', "")).unwrap().0,
        Confidence::Possible
    );
    for text in [
        "d41d8cd98f00b204e9800998ecf8427e",
        "V1StGXR8_Z5jdHi6B-myT",
        "ABCDEFGHJKMNPQRSTVWXYZ0123",
        "hello",
    ] {
        assert_eq!(recognize(text), None, "{text}");
    }
    // The first mode has no text, so a value from another tool opens the second one.
    assert_eq!(TOOL.receive(&V4.into()).unwrap().mode(), READ);
    testing::check(&[Box::new(TOOL)]);
}

#[test]
fn a_mark_at_the_start_of_a_list_is_no_part_of_a_value() {
    let report = read(&format!("\u{feff}{V4}\r\n{V7}\r\n")).unwrap();
    let has_note = |part: &Part| matches!(part, Part::Note(_));
    assert!(!report.parts.iter().any(has_note), "{report:?}");
    assert!(read(&format!("\u{feff}{V4}")).is_ok());
}
