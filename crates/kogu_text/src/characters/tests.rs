use kogu_tool::{Part, testing::run};

use super::*;

fn inspected(text: &str) -> Report {
    run(&Characters, Input::new("").with("source", text)).unwrap()
}

fn notes(report: &Report) -> Vec<&str> {
    let notes = report.parts.iter().filter_map(|part| match part {
        Part::Note(note) => Some(note.text.as_str()),
        _ => None,
    });
    notes.collect()
}

/// Returns the texts in the rows of the last table.
fn rows(report: &Report) -> Vec<Vec<&str>> {
    let Some(Part::Table(table)) = report.parts.last() else {
        panic!("{report:?}");
    };
    let rows = table.rows.iter();
    rows.map(|row| row.iter().map(|cell| cell.text.as_str()).collect())
        .collect()
}

fn reasons(text: &str) -> Vec<(usize, Reason)> {
    let findings = findings::find(text).into_iter();
    findings
        .map(|finding| (text[..finding.offset].chars().count(), finding.reason))
        .collect()
}

/// The names, the types, and the bytes are from `unicodedata` in Python 3.
#[test]
fn each_character_has_a_name() {
    let report = inspected("a値\u{301}\n👩\u{e000}");
    let expected = [
        [
            "1",
            "a",
            "U+0061",
            "LATIN SMALL LETTER A",
            "Lowercase letter",
            "61",
        ],
        [
            "2",
            "値",
            "U+5024",
            "CJK UNIFIED IDEOGRAPH-5024",
            "Letter without a case",
            "e5 80 a4",
        ],
        [
            "3",
            "◌\u{301}",
            "U+0301",
            "COMBINING ACUTE ACCENT",
            "Mark without a width",
            "cc 81",
        ],
        ["4", "␊", "U+000A", "LINE FEED", "Control character", "0a"],
        ["5", "👩", "U+1F469", "WOMAN", "Other sign", "f0 9f 91 a9"],
        [
            "6",
            "\u{e000}",
            "U+E000",
            "PRIVATE USE CHARACTER",
            "Private use",
            "ee 80 80",
        ],
    ];
    assert_eq!(rows(&report), expected);
    assert!(notes(&report).is_empty());
}

#[test]
fn a_text_has_several_lengths() {
    let report = inspected("e\u{301}👩\u{200d}👩\u{200d}👧 two words\r\n値");
    let facts = [
        ("Characters", "14"),
        ("Code points", "20"),
        ("UTF-8", "36 bytes"),
        ("UTF-16", "23 code units"),
        ("Lines", "2"),
        ("Words", "4"),
    ];
    for (name, value) in facts {
        assert_eq!(report.fact(name), Some(value), "{name}");
    }
}

#[test]
fn unusual_characters_are_findings() {
    use Reason::{Direction, Invisible, Lookalike, Space};

    let cases: [(&str, &[(usize, Reason)]); 13] = [
        ("a\u{200b}b\u{ad}", &[(1, Invisible), (3, Invisible)]),
        (
            "\u{feff}a\0\u{1b}",
            &[(0, Invisible), (2, Invisible), (3, Invisible)],
        ),
        (
            "a\u{a0}b\u{2009}\u{2028}",
            &[(1, Space), (3, Space), (4, Space)],
        ),
        ("x\u{202e}y\u{2066}", &[(1, Direction), (3, Direction)]),
        ("a\u{200d}b", &[(1, Invisible)]),
        ("a\u{fe0f}", &[(1, Invisible)]),
        ("\u{3164}", &[(0, Invisible)]),
        ("p\u{430}ypal", &[(1, Lookalike('a'))]),
        ("Привет, p\u{430}y", &[(9, Lookalike('a'))]),
        ("\u{406}BM", &[(0, Lookalike('I'))]),
        ("\u{430}", &[(0, Lookalike('a'))]),
        ("𝐀", &[(0, Lookalike('A'))]),
        ("a\u{e0041}", &[(1, Invisible)]),
    ];
    for (text, expected) in cases {
        assert_eq!(reasons(text), expected, "{text:?}");
    }
}

#[test]
fn characters_with_a_purpose_are_no_findings() {
    let texts = [
        "tab\tand\r\nline ends",
        "全角　スペースとＡＢＣ、ロー。",
        "👩🏽\u{200d}💻 ❤\u{fe0f}\u{200d}🔥 1\u{fe0f}\u{20e3}",
        "🏴\u{e0067}\u{e0062}\u{e0073}\u{e0063}\u{e0074}\u{e007f}",
        "葛\u{e0100}城市",
        "می\u{200c}خواهم",
        "क्\u{200d}ष",
        "Это обычный русский текст.",
        "Καλημέρα κόσμε",
        "the angle α and β",
        "Ünïcödé",
    ];
    for text in texts {
        assert_eq!(reasons(text), [], "{text}");
    }
}

#[test]
fn findings_have_places_and_sentences() {
    let report = inspected("ab\nc\u{200b}d\u{200b}\u{202e} \u{a0}p\u{430}y");
    let expected = [
        "The text contains 1 character that changes the direction of the text.",
        "The text contains 2 invisible characters.",
        "The text contains 1 special space.",
        "The text contains 1 letter that looks like another letter.",
    ];
    assert_eq!(notes(&report), expected);
    let Some(Part::Table(table)) = report.parts.iter().rev().nth(1) else {
        panic!("{report:?}");
    };
    let row: Vec<_> = table.rows[1]
        .iter()
        .map(|cell| cell.text.as_str())
        .collect();
    assert_eq!(row, ["2", "4", "U+200B", "ZERO WIDTH SPACE", "Invisible"]);
    assert_eq!(table.rows.len(), 5);
}

/// The expected texts are the output of `unicodedata.normalize` in Python 3.
#[test]
fn a_text_changes_its_form() {
    let changed = |form| {
        let input = Input::new("")
            .with("source", "ｶﾞ e\u{301} ① が")
            .with_choice("form", form);
        run(&Characters, input).unwrap().first_text().to_owned()
    };
    assert_eq!(changed("nfc"), "ｶﾞ \u{e9} ① が");
    assert_eq!(changed("nfd"), "ｶﾞ e\u{301} ① か\u{3099}");
    assert_eq!(changed("nfkc"), "ガ \u{e9} 1 が");
    assert_eq!(changed("nfkd"), "カ\u{3099} e\u{301} 1 か\u{3099}");
    let input = Input::new("")
        .with("source", "a")
        .with_choice("form", "nfc");
    let report = run(&Characters, input).unwrap();
    assert_eq!(notes(&report), ["The text needs no change."]);
}

#[test]
fn invisible_characters_go_away() {
    let input = Input::new("")
        .with(
            "source",
            "\u{feff}a\u{200b}b\u{a0}c\u{2028}\u{202e}p\u{430} 👩\u{200d}💻",
        )
        .with("removes_invisible", true);
    let report = run(&Characters, input).unwrap();
    assert_eq!(report.first_text(), "ab c\np\u{430} 👩\u{200d}💻");
}

#[test]
fn short_and_unusual_texts_are_recognized() {
    let recognize = |text| {
        let recognition = Characters.recognize(Clip::Text(text))?;
        Some((recognition.confidence, recognition.description))
    };
    let possible = |text: &str| Some((Confidence::Possible, text.to_owned()));
    assert_eq!(recognize("あ"), possible("HIRAGANA LETTER A, U+3042"));
    assert_eq!(recognize("0123456789"), possible("10 characters"));
    assert_eq!(recognize("a longer text"), None);
    let (confidence, description) = recognize("a longer\u{200b} text").unwrap();
    assert_eq!(confidence, Confidence::Likely);
    assert_eq!(description, "Text with invisible characters");
    let (_, description) = recognize("a longer\u{202e} text").unwrap();
    assert_eq!(
        description,
        "Text with characters that change its direction"
    );
}

#[test]
fn a_long_text_has_a_limit_in_the_tables() {
    let report = inspected(&"a\u{200b}".repeat(CHARACTERS_LIMIT + 1));
    let titles: Vec<_> = report
        .parts
        .iter()
        .filter_map(|part| match part {
            Part::Table(table) => Some((table.title.as_str(), table.rows.len())),
            _ => None,
        })
        .collect();
    let expected = [
        ("Characters to check (the first 2,000)", 2_000),
        ("Characters (the first 2,000)", 2_000),
    ];
    assert_eq!(titles, expected);
}
