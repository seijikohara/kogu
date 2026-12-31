use std::{path::PathBuf, process::Command};

use kogu_tool::{DiffRow, Part, testing::run};

use super::*;

fn input(first: &str, second: &str) -> Input {
    Input::new("").with("source", first).with("other", second)
}

fn compared(first: &str, second: &str) -> Report {
    run(&Compare, input(first, second)).unwrap()
}

fn notes(report: &Report) -> Vec<(Tone, &str)> {
    let notes = report.parts.iter().filter_map(|part| match part {
        Part::Note(note) => Some((note.tone, note.text.as_str())),
        _ => None,
    });
    notes.collect()
}

fn rows(report: &Report) -> &[DiffRow] {
    let rows = report.parts.iter().find_map(|part| match part {
        Part::Diff(diff) => Some(diff.rows.as_slice()),
        _ => None,
    });
    rows.unwrap_or_default()
}

/// Returns each row as text. The brackets contain the changed words.
fn shown(report: &Report) -> Vec<String> {
    let side = |line: &Option<kogu_tool::DiffLine>| {
        let Some(line) = line else {
            return "-".to_owned();
        };
        let mut text = line.text.clone();
        for range in line.changes.iter().rev() {
            text.insert(range.end, ']');
            text.insert(range.start, '[');
        }
        format!("{}:{text}", line.number)
    };
    let rows = rows(report).iter().map(|row| {
        let sign = if row.is_equal { "=" } else { "!" };
        format!("{} {sign} {}", side(&row.left), side(&row.right))
    });
    rows.collect()
}

#[test]
fn equal_texts_have_one_sentence() {
    let report = compared("a\nb\n", "a\nb\n");
    assert_eq!(notes(&report), [(Tone::Good, "The texts are equal.")]);
    assert_eq!(report.parts.len(), 1);
}

#[test]
fn different_lines_show_their_words() {
    let report = compared("a\nport = 80\nc\nold\n", "a\nport = 443\nnew line\nc\n");
    assert_eq!(
        shown(&report),
        [
            "1:a = 1:a",
            "2:port = [80] ! 2:port = [443]",
            "- ! 3:new line",
            "3:c = 4:c",
            "4:old ! -",
        ]
    );
    assert_eq!(report.fact("Added"), Some("1"));
    assert_eq!(report.fact("Removed"), Some("1"));
    assert_eq!(report.fact("Changed"), Some("1"));
    assert_eq!(report.fact("Equal"), Some("2"));
    let expected = (Tone::Plain, "The texts differ in 2 places.");
    assert_eq!(notes(&report), [expected]);
    // The changes are the answer, so the numbers follow them.
    let kinds: Vec<_> = report
        .parts
        .iter()
        .map(|part| match part {
            Part::Note(_) => "note",
            Part::Diff(_) => "diff",
            Part::Facts(_) => "facts",
            Part::Text(_) => "text",
            _ => "other",
        })
        .collect();
    assert_eq!(kinds, ["note", "diff", "facts", "text"]);
}

#[test]
fn a_changed_line_finds_its_similar_line() {
    let first = "x\nlet total = price * amount;\ny\n";
    let second = "x\n// The tax is new.\nlet total = price * amount * tax;\ny\n";
    let report = compared(first, second);
    assert_eq!(
        shown(&report)[1..3],
        [
            "- ! 2:// The tax is new.",
            "2:let total = price * amount; ! 3:let total = price * amount[ * tax];",
        ]
    );
}

#[test]
fn japanese_words_have_changes() {
    let report = compared("今日は晴れです。\n", "今日は雨です。\n");
    assert_eq!(
        shown(&report),
        ["1:今日は[晴れ]です。 ! 1:今日は[雨]です。"]
    );
}

#[test]
fn ignored_differences_are_no_changes() {
    let texts = ("a  b\nC\n\nd\n", "a b\nc\nd\n\n");
    let ignore = |names: &[&'static str]| {
        let input = names.iter().fold(input(texts.0, texts.1), |input, name| {
            input.with(name, true)
        });
        run(&Compare, input).unwrap()
    };
    let report = ignore(&["ignores_spaces", "ignores_case", "ignores_blank_lines"]);
    let expected = "The texts are equal if the comparison ignores spaces, case, and blank lines.";
    assert_eq!(notes(&report), [(Tone::Good, expected)]);
    assert_eq!(report.parts.len(), 1);
    let report = ignore(&["ignores_spaces", "ignores_blank_lines"]);
    assert_eq!(
        shown(&report),
        [
            "1:a  b = 1:a b",
            "2:C ! -",
            "- ! 2:c",
            "3: = -",
            "4:d = 3:d",
            "- = 4:",
        ]
    );
}

#[test]
fn line_ends_are_different_from_lines() {
    let report = compared("a\r\nb\r\n", "a\nb");
    let expected = [
        (
            Tone::Caution,
            "The lines of the texts are equal, but not all bytes.",
        ),
        (
            Tone::Caution,
            "The first text has the line ends CRLF, and the second text has LF.",
        ),
        (Tone::Caution, "Only the first text ends with a line end."),
    ];
    assert_eq!(notes(&report), expected);
    assert!(rows(&report).is_empty());
    let patch = "--- a/text.txt\n+++ b/text.txt\n@@ -1,2 +1,2 @@\n-a\r\n-b\r\n+a\n+b\n\
                 \\ No newline at end of file\n";
    assert_eq!(report.first_text(), patch);
    let report = compared("\u{feff}a", "a");
    assert_eq!(
        notes(&report)[1].1,
        "Only the first text starts with a byte order mark."
    );
}

/// The expected text is the output of `diff -u`, except for the names.
#[test]
fn a_patch_has_three_lines_around_a_change() {
    let first: String = (1..=20).map(|line| format!("{line}\n")).collect();
    let second = first.replace("\n5\n", "\nfive\n").replace("\n18\n", "\n");
    let report = compared(&first, &second);
    let expected = "\
--- a/text.txt
+++ b/text.txt
@@ -2,7 +2,7 @@
 2
 3
 4
-5
+five
 6
 7
 8
@@ -15,6 +15,5 @@
 15
 16
 17
-18
 19
 20
";
    assert_eq!(report.first_text(), expected);
}

/// Changes a file with a patch, and returns the new content.
fn apply(program: &str, first: &str, patch: &str) -> String {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("text.txt"), first).unwrap();
    std::fs::write(folder.path().join("changes.patch"), patch).unwrap();
    let mut command = Command::new(program);
    match program {
        "git" => command.args(["apply", "--unidiff-zero", "changes.patch"]),
        _ => command.args(["-s", "-p1", "-i", "changes.patch"]),
    };
    // The folder is not in a repository, and Git must not look for one above it.
    command.env("GIT_CEILING_DIRECTORIES", folder.path());
    let output = command.current_dir(folder.path()).output().unwrap();
    assert!(output.status.success(), "{program}: {output:?}\n{patch}");
    std::fs::read_to_string(folder.path().join("text.txt")).unwrap_or_default()
}

fn random_text(random: &mut fastrand::Rng) -> String {
    let mut text = String::new();
    for _ in 0..random.usize(1..25) {
        text.push_str(
            random
                .choice(["a", "b c", "", "値 1", "d", " ", "e"])
                .unwrap(),
        );
        text.push_str(random.choice(["\n", "\n", "\n", "\r\n"]).unwrap());
    }
    if random.bool() {
        text.truncate(text.trim_end_matches(['\r', '\n']).len());
        text.push('z');
    }
    text
}

#[test]
fn git_and_patch_accept_each_patch() {
    let mut random = fastrand::Rng::with_seed(1);
    for _ in 0..25 {
        let (first, second) = (random_text(&mut random), random_text(&mut random));
        let report = compared(&first, &second);
        if first == second {
            continue;
        }
        let patch = report.first_text();
        for program in ["git", "patch"] {
            assert_eq!(apply(program, &first, patch), second, "{program}\n{patch}");
        }
    }
}

/// The four combinations of two texts with and without a byte order mark.
const MARKS: [(&str, &str); 4] = [
    ("\u{feff}", "\u{feff}"),
    ("\u{feff}", ""),
    ("", "\u{feff}"),
    ("", ""),
];

#[test]
fn a_patch_keeps_the_byte_order_mark() {
    let texts = [
        ("a\nb\n", "a\nc\n"),
        ("a\nb\n", "c\nb\n"),
        ("a\nb\n", "a\nb\n"),
        ("a\nb\n", "new\na\nb\n"),
        ("old\na\nb\n", "a\nb\n"),
        ("a\r\n", "a"),
        ("", "a\n"),
        ("a\n", ""),
        ("", ""),
        ("1\n2\n3\n4\n5\n6\n", "1\n2\n3\n4\n5\nsix\n"),
    ];
    let mut random = fastrand::Rng::with_seed(5);
    let mut random = || (random_text(&mut random), random_text(&mut random));
    let mut texts: Vec<_> = texts
        .map(|(first, second)| (first.to_owned(), second.to_owned()))
        .to_vec();
    texts.extend((0..10).map(|_| random()));
    for (first, second) in texts {
        for (first_mark, second_mark) in MARKS {
            let first = format!("{first_mark}{first}");
            let second = format!("{second_mark}{second}");
            if first == second {
                continue;
            }
            // A file can be empty, but `run` of the tests accepts no empty text.
            let report = Compare.run(&input(&first, &second), &Control::default());
            let report = report.unwrap();
            let patch = report.first_text();
            for program in ["git", "/usr/bin/patch"] {
                assert_eq!(apply(program, &first, patch), second, "{program}\n{patch}");
            }
        }
    }
    // The output of `diff -u`, except for the names.
    let report = compared("\u{feff}a\nb\n", "\u{feff}a\nc\n");
    let patch = "--- a/text.txt\n+++ b/text.txt\n@@ -1,2 +1,2 @@\n \u{feff}a\n-b\n+c\n";
    assert_eq!(report.first_text(), patch);
    let report = compared("\u{feff}a\nb\n", "a\nb\n");
    let patch = "--- a/text.txt\n+++ b/text.txt\n@@ -1,2 +1,2 @@\n-\u{feff}a\n+a\n b\n";
    assert_eq!(report.first_text(), patch);
}

#[test]
fn an_ignored_difference_stays_next_to_a_byte_order_mark() {
    for (first_mark, second_mark) in MARKS {
        let first = format!("{first_mark}\na  b\nC\n");
        let second = format!("{second_mark}a b\nD\n");
        let input = input(&first, &second)
            .with("ignores_spaces", true)
            .with("ignores_blank_lines", true);
        let report = run(&Compare, input).unwrap();
        for program in ["git", "/usr/bin/patch"] {
            let changed = apply(program, &first, report.first_text());
            assert_eq!(changed, format!("{second_mark}\na  b\nD\n"));
        }
    }
}

#[test]
fn a_patch_with_ignored_differences_fits_the_first_text() {
    let mut random = fastrand::Rng::with_seed(2);
    for _ in 0..25 {
        let (first, second) = (random_text(&mut random), random_text(&mut random));
        let input = input(&first, &second)
            .with("ignores_spaces", true)
            .with("ignores_blank_lines", true);
        let report = run(&Compare, input.clone()).unwrap();
        let patch = report.first_text();
        if patch.is_empty() {
            continue;
        }
        let changed = apply("git", &first, patch);
        let input = input.with("source", changed);
        let report = run(&Compare, input).unwrap();
        assert!(rows(&report).is_empty(), "{first:?} {second:?}\n{patch}");
    }
}

#[test]
fn an_empty_file_has_no_line() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("text.txt");
    std::fs::write(&path, "").unwrap();
    let input = input("", "a\n").with("source", vec![path]);
    let report = run(&Compare, input).unwrap();
    let patch = "--- a/text.txt\n+++ b/text.txt\n@@ -0,0 +1,1 @@\n+a\n";
    assert_eq!(report.first_text(), patch);
    assert_eq!(apply("git", "", patch), "a\n");
}

#[test]
fn a_file_gives_its_name_to_the_patch() {
    let folder = tempfile::tempdir().unwrap();
    let paths: Vec<PathBuf> = ["my notes.txt", "b\"c.txt"]
        .iter()
        .map(|name| folder.path().join(name))
        .collect();
    std::fs::write(&paths[0], "a\n").unwrap();
    std::fs::write(&paths[1], "b\n").unwrap();
    let recognition = Compare.recognize(Clip::Paths(&paths)).unwrap();
    assert_eq!(recognition.confidence, Confidence::Possible);
    let report = run(&Compare, recognition.input).unwrap();
    let start = "--- a/my notes.txt\t\n+++ b/my notes.txt\t\n";
    assert!(report.first_text().starts_with(start), "{report:?}");
    assert_eq!(patch_name(Content::File(&paths[1])), PATCH_NAME);
    std::fs::write(&paths[1], b"\0\x01").unwrap();
    assert_eq!(Compare.recognize(Clip::Paths(&paths)), None);
    assert_eq!(Compare.recognize(Clip::Paths(&paths[..1])), None);
    let input = input("a", "").with("other", vec![paths[1].clone(), paths[0].clone()]);
    std::fs::write(&paths[1], b"\xff").unwrap();
    let problem = run(&Compare, input).unwrap_err();
    assert_eq!(problem.field, Some("other"));
}

/// Returns 50,000 lines, and the same lines with 5,000 changes.
fn long_texts() -> (String, String) {
    let line = |index: usize| format!("line {index} of the text\n");
    let first = (0..50_000).map(line).collect();
    let second = (0..50_000).map(|index| match index % 10 {
        0 => format!("line {index} of the new text\n"),
        _ => line(index),
    });
    (first, second.collect())
}

#[test]
fn a_long_comparison_finds_all_changes() {
    let (first, second) = long_texts();
    // The code of the tests is much slower than the code of the app.
    let deadline = Instant::now() + Duration::from_secs(60);
    let control = Control::default();
    let report = report(&first, &second, Options::default(), "a", deadline, &control);
    let report = report.unwrap();
    assert_eq!(report.fact("Changed"), Some("5,000"));
    assert_eq!(report.fact("Equal"), Some("45,000"));
    assert_eq!(notes(&report).len(), 1);
}

#[test]
fn a_comparison_without_time_is_coarse() {
    let (first, second) = long_texts();
    let deadline = Instant::now();
    let control = Control::default();
    let options = Options::default();
    let report = report(&first, &second, options, "text.txt", deadline, &control).unwrap();
    let (tone, note) = notes(&report)[1];
    assert_eq!(tone, Tone::Caution);
    assert!(note.starts_with("The texts are too different"), "{note}");
    assert_eq!(apply("git", &first, report.first_text()), second);
}

#[test]
fn very_different_texts_end_in_time() {
    let (first, _) = long_texts();
    let mut lines: Vec<_> = first.lines().collect();
    fastrand::Rng::with_seed(3).shuffle(&mut lines);
    let long = "word ".repeat(200_000);
    // Many equal lines at random places are the hardest input for the algorithm.
    let mut random = fastrand::Rng::with_seed(4);
    let mut few = || -> String {
        let lines = (0..50_000).map(|_| ["a\n", "b\n", "c\n", "}\n"][random.usize(0..4)]);
        lines.collect()
    };
    let texts = [
        (first.clone(), lines.join("\n")),
        (long.clone(), long + "a"),
        (few(), few()),
    ];
    for (first, second) in texts {
        let started = Instant::now();
        assert!(!rows(&compared(&first, &second)).is_empty());
        let elapsed = started.elapsed();
        assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
    }
}

#[test]
fn a_canceled_comparison_stops() {
    let control = Control::default();
    control.cancel();
    let result = Compare.run(&input("a", "b"), &control);
    assert!(result.unwrap_err().is_canceled());
}
