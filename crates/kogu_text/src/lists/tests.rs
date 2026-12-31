use kogu_tool::{Part, testing::run};

use super::*;

fn texts(report: &Report) -> Vec<(&str, &str)> {
    let texts = report.parts.iter().filter_map(|part| match part {
        Part::Text(text) => Some((text.title.as_str(), text.content.as_str())),
        _ => None,
    });
    texts.collect()
}

fn note(report: &Report) -> Option<&str> {
    report.parts.iter().find_map(|part| match part {
        Part::Note(note) => Some(note.text.as_str()),
        _ => None,
    })
}

fn cleaned(source: &str, change: impl Fn(Input) -> Input) -> Report {
    run(&Lists, change(Input::new(CLEAN).with("source", source))).unwrap()
}

#[test]
fn two_lists_have_four_results() {
    let input = Input::new(COMPARE)
        .with("source", "b\r\na\r\n B \r\nb\r\n\r\n値")
        .with("other", "a\nc\nc\n");
    let report = run(&Lists, input.clone()).unwrap();
    let expected = [
        ("Only in the first list", "b\r\nB\r\n値\r\n"),
        ("Only in the second list", "c\r\n"),
        ("In both lists", "a\r\n"),
        ("In one or both lists", "b\r\na\r\nB\r\n値\r\nc\r\n"),
    ];
    assert_eq!(texts(&report), expected);
    assert_eq!(report.fact("First list"), Some("5"));
    assert_eq!(report.fact("In one or both lists"), Some("5"));
    let report = run(&Lists, input.clone().with("ignores_case", true)).unwrap();
    assert_eq!(report.fact("Only in the first list"), Some("2"));
    let report = run(&Lists, input.with("trims", false)).unwrap();
    assert!(texts(&report)[0].1.contains(" B "));
}

#[test]
fn equal_and_different_lists_have_a_sentence() {
    let compared = |first: &str, second: &str| {
        let input = Input::new(COMPARE)
            .with("source", first)
            .with("other", second);
        run(&Lists, input).unwrap()
    };
    let report = compared("a\nb", "b\na\na\n");
    assert_eq!(note(&report), Some("Both lists contain the same entries."));
    assert_eq!(texts(&report).len(), 2);
    let report = compared("a", "b");
    assert_eq!(note(&report), Some("The lists have no common entry."));
    assert_eq!(note(&compared(" ", "\n")), Some("Both lists are empty."));
}

#[test]
fn a_list_becomes_clean() {
    let source = "b\n a \n\nb\nC\n";
    let report = cleaned(source, |input| input);
    assert_eq!(report.first_text(), "b\na\nC\n");
    assert_eq!(report.fact("Lines"), Some("3"));
    assert_eq!(report.fact("Removed duplicates"), Some("1"));
    assert_eq!(report.fact("Removed empty lines"), Some("1"));
    let report = cleaned(source, |input| input.with_choice("order", "ascending"));
    assert_eq!(report.first_text(), "a\nb\nC\n");
    let report = cleaned(source, |input| {
        let input = input.with("trims", false);
        input
            .with("removes_duplicates", false)
            .with_choice("order", "reverse")
    });
    assert_eq!(report.first_text(), "C\nb\n\n a \nb\n");
    assert_eq!(cleaned("a\r\nb\r\na", |input| input).first_text(), "a\r\nb");
    let report = cleaned("\na", |input| {
        input.with("trims", false).with_choice("order", "reverse")
    });
    assert_eq!(report.first_text(), "a\n");
    assert_eq!(cleaned(" ", |input| input).first_text(), "");
}

#[test]
fn equal_lines_have_a_count() {
    let report = cleaned("a\nb\nb\nc\nb\nc", |input| input.with("counts", true));
    let Some(Part::Table(table)) = report.parts.last() else {
        panic!("{report:?}");
    };
    let rows: Vec<_> = table
        .rows
        .iter()
        .map(|row| (row[0].text.as_str(), row[1].text.as_str()))
        .collect();
    assert_eq!(rows, [("3", "b"), ("2", "c"), ("1", "a")]);
}

#[test]
fn only_a_shuffle_has_a_button() {
    let input = Input::new(CLEAN).with_choice("order", SHUFFLE);
    assert_eq!(Lists.trigger(&input), Trigger::Again { label: "Shuffle" });
    let mut other = input;
    other.set_mode(COMPARE);
    assert_eq!(Lists.trigger(&other), Trigger::Live);
}

#[test]
fn lines_become_a_text_and_a_text_becomes_lines() {
    let changed = |task, source: &str, values: &[(&'static str, &str)]| {
        let input = Input::new(JOIN)
            .with("source", source)
            .with_choice("task", task);
        let input = values
            .iter()
            .fold(input, |input, (id, value)| input.with(id, *value));
        run(&Lists, input).unwrap().first_text().to_owned()
    };
    assert_eq!(changed(JOIN, "a\n b\r\n\nc\n", &[]), "a, b, c");
    assert_eq!(changed(JOIN, "a\nb", &[("separator", "")]), "ab");
    let quotes = [("separator", ",\\n"), ("prefix", "'"), ("suffix", "'")];
    assert_eq!(changed(JOIN, "a\nb", &quotes), "'a',\n'b'");
    assert_eq!(changed(SPLIT, "a, b,c,,\n", &[]), "a\nb\nc\n");
    assert_eq!(changed(SPLIT, "a\tb", &[("separator", "\\t")]), "a\nb\n");
    let input = Input::new(JOIN)
        .with("source", "a; b;;c\r\n")
        .with_choice("task", SPLIT)
        .with("separator", ";")
        .with("trims", false);
    assert_eq!(run(&Lists, input).unwrap().first_text(), "a\n b\n\nc\n");
}

#[test]
fn a_split_needs_a_separator() {
    let input = Input::new(JOIN)
        .with("source", "a b")
        .with_choice("task", SPLIT)
        .with("separator", "");
    let problem = run(&Lists, input.clone()).unwrap_err();
    assert_eq!(problem.field, Some("separator"));
    let spaces = run(&Lists, input.with("separator", " ")).unwrap();
    assert_eq!(spaces.first_text(), "a\nb\n");
}

#[test]
fn an_escape_is_one_character() {
    assert_eq!(unescape("\\t\\n\\r\\\\n\\x\\"), "\t\n\r\\n\\x\\");
}

#[test]
fn a_byte_order_mark_is_no_part_of_an_entry() {
    let mark = "The text starts with a byte order mark. The result does not contain the mark.";
    let compared = |first: &str, second: &str| {
        let input = Input::new(COMPARE);
        run(&Lists, input.with("source", first).with("other", second)).unwrap()
    };
    let notes = |report: &Report| -> Vec<String> {
        let notes = report.parts.iter().filter_map(|part| match part {
            Part::Note(note) => Some(note.text.clone()),
            _ => None,
        });
        notes.collect()
    };
    let equal = "Both lists contain the same entries.";
    let cases = [
        (
            "\u{feff}a\nb\n",
            "b\na\n",
            Some("Only the first list starts with a byte order mark."),
        ),
        (
            "a\nb\n",
            "\u{feff}b\na\n",
            Some("Only the second list starts with a byte order mark."),
        ),
        (
            "\u{feff}a\nb\n",
            "\u{feff}b\na\n",
            Some("Both lists start with a byte order mark."),
        ),
        ("a\nb\n", "b\na\n", None),
    ];
    for (first, second, expected) in cases {
        let report = compared(first, second);
        let notes = notes(&report);
        assert_eq!(notes[0], equal);
        assert_eq!(notes.get(1).map(String::as_str), expected);
        assert_eq!(texts(&report)[0], ("In both lists", "a\nb\n"));
    }
    let report = cleaned("\u{feff}a\nb\na\n", |input| input);
    assert_eq!(report.first_text(), "a\nb\n");
    assert_eq!(notes(&report), [mark]);
    for (task, expected) in [("join", "'a','b'"), (SPLIT, "'a'\n'b'\n")] {
        let input = Input::new(JOIN)
            .with(
                "source",
                if task == SPLIT {
                    "\u{feff}a,b"
                } else {
                    "\u{feff}a\nb"
                },
            )
            .with("separator", ",")
            .with("prefix", "'")
            .with("suffix", "'")
            .with_choice("task", if task == SPLIT { SPLIT } else { TASKS[0].id });
        let report = run(&Lists, input).unwrap();
        assert_eq!(report.first_text(), expected);
        assert_eq!(notes(&report), [mark]);
    }
}
