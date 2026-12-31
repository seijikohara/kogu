use std::time::Instant;

use kogu_tool::{Part, testing::run};

use super::*;

/// A time limit that no test reaches.
const MINUTE: Duration = Duration::from_secs(60);

fn input(pattern: &str, text: &str) -> Input {
    Input::new("").with("pattern", pattern).with("source", text)
}

fn found(pattern: &str, text: &str, engine: &'static str) -> Report {
    run(&Regex, input(pattern, text).with_choice("engine", engine)).unwrap()
}

/// The places of the groups in each match, in characters.
type Spans = Vec<Vec<Option<(usize, usize)>>>;

/// Returns the places of the matches and of the groups.
fn spans(pattern: &str, flags: Flags, engine: Engine, text: &str) -> Spans {
    let compiled = engine::compile(pattern, flags, engine, text.len()).unwrap();
    let found = compiled.find(&Arc::from(text), MINUTE, &Control::default());
    let found = found.unwrap();
    assert_eq!(found.stop, None);
    let place = |offset: usize| text[..offset].chars().count();
    let groups = |groups: &Groups| {
        let groups = groups.iter().map(|group| {
            let group = group.as_ref()?;
            Some((place(group.start), place(group.end)))
        });
        groups.collect()
    };
    found.matches.iter().map(groups).collect()
}

fn notes(report: &Report) -> Vec<(Tone, &str)> {
    let notes = report.parts.iter().filter_map(|part| match part {
        Part::Note(note) => Some((note.tone, note.text.as_str())),
        _ => None,
    });
    notes.collect()
}

fn rows(report: &Report) -> Vec<Vec<&str>> {
    let table = report.parts.iter().find_map(|part| match part {
        Part::Table(table) => Some(table),
        _ => None,
    });
    let rows = table.map_or(&[][..], |table| &table.rows);
    rows.iter()
        .map(|row| row.iter().map(|cell| cell.text.as_str()).collect())
        .collect()
}

/// Returns the explanation with two spaces for each level.
fn explanation(pattern: &str) -> String {
    fn write(nodes: &[Node], level: usize, text: &mut String) {
        for node in nodes {
            text.push_str(&"  ".repeat(level));
            text.push_str(&format!("{} <{}>\n", node.phrase, node.source));
            write(&node.children, level + 1, text);
        }
    }
    let mut text = String::new();
    write(
        &syntax::parse(pattern, Flags::default(), true),
        0,
        &mut text,
    );
    text
}
/// The expected places are the output of `re.finditer` in Python 3.
#[test]
fn both_engines_find_the_matches() {
    let line = "2026-12-31, 値=1, aa bb ab\nfoo bar\n";
    let words = "aa bb ab";
    let multiline = Flags {
        is_multiline: true,
        ..Flags::default()
    };
    let plain = Flags::default();
    let one = |start, end| vec![Some((start, end))];
    let two = |first, second| vec![Some(first), Some(second)];
    let all = |start: usize, end: usize| (start..=end).map(|at| one(at, at)).collect();
    let cases: Vec<(&str, Flags, &str, Spans)> = vec![
        (
            r"(\w)\1",
            plain,
            line,
            vec![
                two((17, 19), (17, 18)),
                two((20, 22), (20, 21)),
                two((27, 29), (27, 28)),
            ],
        ),
        (r"(?<=\d-)\d+(?=,)", plain, line, vec![one(8, 10)]),
        (
            r"\b",
            plain,
            words,
            [0, 2, 3, 5, 6, 8].map(|at| one(at, at)).to_vec(),
        ),
        (
            r"^\w*",
            multiline,
            line,
            vec![one(0, 4), one(26, 29), one(34, 34)],
        ),
        (
            r"(\d+)|(値)",
            plain,
            &line[..17],
            vec![
                vec![Some((0, 4)), Some((0, 4)), None],
                vec![Some((5, 7)), Some((5, 7)), None],
                vec![Some((8, 10)), Some((8, 10)), None],
                vec![Some((12, 13)), None, Some((12, 13))],
                vec![Some((14, 15)), Some((14, 15)), None],
            ],
        ),
        (
            "a*",
            plain,
            words,
            [
                (0, 2),
                (2, 2),
                (3, 3),
                (4, 4),
                (5, 5),
                (6, 7),
                (7, 7),
                (8, 8),
            ]
            .map(|(start, end)| one(start, end))
            .to_vec(),
        ),
        ("a*+a", plain, words, vec![]),
        (
            r"(?=(\w+))\w",
            plain,
            words,
            vec![
                two((0, 1), (0, 2)),
                two((1, 2), (1, 2)),
                two((3, 4), (3, 5)),
                two((4, 5), (4, 5)),
                two((6, 7), (6, 8)),
                two((7, 8), (7, 8)),
            ],
        ),
        ("x*", plain, words, all(0, 8)),
        ("(?!x)", plain, words, all(0, 8)),
    ];
    for (pattern, flags, text, expected) in cases {
        let found = spans(pattern, flags, Engine::Backtracking, text);
        assert_eq!(found, expected, "{pattern}");
    }
    // The documentation of the crate `regex` defines the empty matches of the engine.
    let found = spans("a*", plain, Engine::Linear, "aab");
    assert_eq!(found, [one(0, 2), one(3, 3)]);
}

#[test]
fn special_places_have_matches() {
    let spans = |pattern, text| spans(pattern, Flags::default(), Engine::Backtracking, text);
    // The rules of PCRE: `\K` moves the start, and `\G` is the end of the last match.
    assert_eq!(
        spans(r"key=\K\w+", "key=値1 key=b"),
        [[Some((4, 6))], [Some((11, 12))]]
    );
    assert_eq!(spans(r"\Ga", "aaba"), [[Some((0, 1))], [Some((1, 2))]]);
    assert_eq!(spans(r"(?>a+)b", "aab"), [[Some((0, 3))]]);
}

#[test]
fn a_result_contains_all_parts() {
    let report = run(&Regex, Regex.example("").unwrap()).unwrap();
    assert_eq!(notes(&report), [(Tone::Plain, "The text has 3 matches.")]);
    assert_eq!(
        report.first_text(),
        "example.com on 2026-12-31/index.html\nshop.example.com on 2026-12-31/cart?id=42\n\
         example.com on 2026-12-31/login\n"
    );
    let rows = rows(&report);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[1][..3], ["2", "2", "1"]);
    assert_eq!(rows[2][4..], ["2026-12-31", "POST", "example.com"]);
    let Some(Part::Marks(marks)) = report.parts.get(1) else {
        panic!("{report:?}");
    };
    let labels: Vec<_> = marks.marks[..4]
        .iter()
        .map(|mark| (mark.color, mark.label.as_str()))
        .collect();
    let expected = [
        (0, "Match 1"),
        (1, "Group 1: date"),
        (2, "Group 2"),
        (3, "Group 3: host"),
    ];
    assert_eq!(labels, expected);
}

#[test]
fn a_pattern_with_slashes_has_its_flags() {
    let report = found("/A(b)?/i", "ab a", BACKTRACKING);
    assert_eq!(rows(&report).len(), 2);
    let problem = run(&Regex, input("/a(/i", "a")).unwrap_err();
    assert_eq!(problem.message, "The group has no closing parenthesis.");
    assert_eq!(problem.place, Some(2..3));
    assert_eq!(problem.field, Some("pattern"));
}

#[test]
fn a_missing_match_and_an_empty_replacement_have_a_result() {
    let report = found("x", "abc", LINEAR);
    assert_eq!(notes(&report), [(Tone::Plain, "The text has no match.")]);
    assert!(rows(&report).is_empty());
    let report = run(&Regex, input("b+", "abbc").with("replacement", "${}")).unwrap();
    assert_eq!(report.first_text(), "ac");
}

#[test]
fn a_wrong_pattern_has_a_place() {
    let cases = [
        ("a[b", 1..2, "The set of characters has no closing bracket."),
        ("a)", 1..2, "The closing parenthesis has no group."),
        ("値*[z-a]", 5..8, "The range z-a ends before its start."),
        ("*a", 0..1, "The repetition has no character before it."),
        ("a\\", 1..2, "The pattern ends with a backslash."),
        (
            "\\p{Nothing}",
            0..11,
            "Unicode has no property \\p{Nothing}.",
        ),
    ];
    for engine in [BACKTRACKING, LINEAR] {
        for (pattern, place, message) in cases.clone() {
            let input = input(pattern, "a").with_choice("engine", engine);
            let problem = run(&Regex, input).unwrap_err();
            assert_eq!(problem.message, message, "{pattern}");
            assert_eq!(problem.place, Some(place), "{pattern}");
        }
    }
    let problem = run(&Regex, input("(?=a)(b", "a")).unwrap_err();
    assert_eq!(problem.message, "The group has no closing parenthesis.");
    let problem = run(&Regex, input("(?=a)\\3", "a")).unwrap_err();
    assert!(problem.message.contains("group"), "{}", problem.message);
}

#[test]
fn the_linear_engine_names_a_part_that_it_does_not_support() {
    let cases = [
        ("a(?=b)", 1..4, "look-ahead (?=."),
        ("a(?<!b)", 1..5, "negative look-behind (?<!."),
        ("(a)\\1", 3..5, "references such as \\1."),
        ("a\\Kb", 1..3, "\\K."),
        ("(?>a)", 2..3, ">."),
    ];
    for (pattern, place, name) in cases {
        let input = input(pattern, "a").with_choice("engine", LINEAR);
        let problem = run(&Regex, input).unwrap_err();
        let message = format!("The linear time engine does not support {name}");
        assert_eq!(problem.message, message);
        assert_eq!(problem.place, Some(place));
        assert_eq!(problem.hint, "Select the engine Backtracking.");
    }
}

#[test]
fn a_slow_pattern_stops() {
    let text = format!("ok {}!", "a".repeat(40));
    let started = Instant::now();
    let report = found(r"(\w)\1*(a|aa)+\1$", &text, BACKTRACKING);
    let (tone, note) = notes(&report)[0];
    assert_eq!(tone, Tone::Bad);
    assert!(
        note.starts_with("The pattern is extremely slow for the text.")
            || note.starts_with("The pattern is slow for the text."),
        "{note}"
    );
    assert!(started.elapsed() < Duration::from_secs(20));
    // Each search reads the complete rest of the text.
    let text = "a".repeat(1_000_000);
    let started = Instant::now();
    let report = found("(?=a*b)a", &text, BACKTRACKING);
    assert_eq!(notes(&report)[0].0, Tone::Bad);
    assert!(started.elapsed() < Duration::from_secs(20));
}

/// One search at the first place reads the rest of the text for each character.
#[test]
fn one_long_search_ends_at_the_time_limit() {
    let text = "{\"id\":12345,\"name\":\"value\"},".repeat(1_500);
    let report = found("^(?:(?!.*secret).)*$", &text, BACKTRACKING);
    let (tone, note) = notes(&report)[0];
    assert_eq!(tone, Tone::Bad);
    let expected = "The pattern is slow for the text. The search stopped at line 1, column 1 \
                    after 800 ms.";
    assert_eq!(note, expected);
}

#[test]
fn a_different_meaning_in_other_languages_has_a_caution() {
    let cautions = |pattern: &str, text: &str, engine| -> Vec<String> {
        let report = found(pattern, text, engine);
        let notes = notes(&report).into_iter();
        let cautions = notes.filter(|(tone, _)| *tone == Tone::Caution);
        cautions.map(|(_, note)| note.to_owned()).collect()
    };
    // The manual page `pcrepattern` and the class `Pattern` of Java define `\h`.
    let hexadecimal = "In PCRE and Java, \\h matches a horizontal space. The engine reads a \
                       hexadecimal digit.";
    for pattern in [r"\h+", r"a|(\h)", r"[\h-]", r"[^a\h]"] {
        assert_eq!(
            cautions(pattern, "a", BACKTRACKING),
            [hexadecimal],
            "{pattern}"
        );
    }
    let other = "In PCRE and Java, \\H matches all characters except horizontal spaces. The \
                 engine excludes hexadecimal digits.";
    assert_eq!(cautions(r"\H", "a", BACKTRACKING), [other]);
    // The documentation of the module `re` in Python: `$` matches at the end and "just
    // before the newline at the end of the string".
    let end = "In PCRE, Java, .NET, and Python, $ also matches before the last line end of the \
               text. The engine matches only the end of the text.";
    for engine in [BACKTRACKING, LINEAR] {
        for pattern in ["a$", "(?:a|b$)", "(?m:^)a$"] {
            assert_eq!(cautions(pattern, "a\n", engine), [end], "{pattern}");
            assert!(cautions(pattern, "a", engine).is_empty(), "{pattern}");
        }
        for pattern in ["(?m)a$", r"a\$", "[$]", r"a\z", "/a$/m"] {
            assert!(cautions(pattern, "a\n", engine).is_empty(), "{pattern}");
        }
        // The documentation of the crate `regex` defines the operations between sets.
        for (pattern, sign) in [
            (r"[\w&&[^\d]]", "&&"),
            ("[+--]", "--"),
            ("[a-z--b]", "--"),
            ("[^ab~~bc]", "~~"),
            ("[a[b&&c]]", "&&"),
        ] {
            let expected = format!(
                "The engine reads {sign} in the set {pattern} as an operation between two sets. \
                 PCRE and Python read the characters."
            );
            assert_eq!(cautions(pattern, "a", engine), [expected]);
        }
        let expected = "The engine reads -- in the set [a-z--b] as an operation";
        let found = cautions("x[a-z--b]{2,}", "a", engine);
        assert!(found[0].starts_with(expected), "{found:?}");
        for pattern in ["[--a]", "[^-a]", r"[\&&]", r"[a\--]", "[a&-]", "--&&~~"] {
            assert!(cautions(pattern, "a", engine).is_empty(), "{pattern}");
        }
    }
}

#[test]
fn a_repeated_repetition_has_a_caution() {
    let ambiguous = |pattern: &str| {
        let nodes = syntax::parse(pattern, Flags::default(), true);
        syntax::find_ambiguous(&nodes).map(|node| node.source.clone())
    };
    let cases = [
        ("(a+)+$", "(a+)+"),
        ("x(?:\\w+\\s?)*y", "(?:\\w+\\s?)*"),
        ("(a|b*)+", "(a|b*)+"),
        ("((a+))*", "((a+))*"),
    ];
    for (pattern, source) in cases {
        assert_eq!(ambiguous(pattern).as_deref(), Some(source), "{pattern}");
    }
    for pattern in [
        "(a+b)+",
        "(?>a+)+",
        "(a++)+",
        "(a{2})+",
        "(a+){3}",
        "(\\d+\\.)*",
    ] {
        assert_eq!(ambiguous(pattern), None, "{pattern}");
    }
    let report = found("(a+)+", "a", BACKTRACKING);
    assert_eq!(notes(&report)[1].0, Tone::Caution);
    assert_eq!(notes(&found("(a+)+", "a", LINEAR)).len(), 1);
}

#[test]
fn a_pattern_has_an_explanation() {
    let pattern = r#"^ab+?(?<year>\d{4})-(?:x|[a-z_]|)\k<year>(?!"\t")[^\s,]{2,}+$"#;
    let expected = r#"The start of the text <^>
"a" <a>
"b", one or more times, as few as possible <b+?>
Group 1: year <(?<year>\d{4})>
  A digit, 4 times <\d{4}>
"-" <->
Group without a number <(?:x|[a-z_]|)>
  One of 3 alternatives <x|[a-z_]|>
    "x" <x>
    One of "a" to "z", "_" <[a-z_]>
    Nothing <>
The same text as group year <\k<year>>
Not followed by <(?!"\t")>
  ""\t"" <"\t">
Any character except a space or a line end, "," , 2 or more times, without another try <[^\s,]{2,}+>
The end of the text <$>
"#;
    assert_eq!(
        explanation(pattern),
        expected.replace("\",\" , 2", "\",\", 2")
    );
}

#[test]
fn special_syntax_has_an_explanation() {
    let cases = [
        (
            r"[]a[:digit:]-]",
            "One of \"]\", \"a\", a digit from ASCII, \"-\"",
        ),
        (r"[\d]", "A digit"),
        ("[--a]", "One of \"-\", \"a\""),
        (r"[\w&&[^\d]]", r"One of the set [\w&&[^\d]]"),
        (r"\p{Greek}", "A character with the Unicode property Greek"),
        (r"\PL", "A character without the Unicode property L"),
        (r"\x41\u{3042}", "\"Aあ\""),
        (r"(?#note)", "Comment: note"),
        (
            r"(?(1)a|b)",
            "If group 1 has a match, the first alternative",
        ),
        (r"(?i)", "From here: other flags"),
        (r"\R", "A line end"),
        (r"a{,3}", "\"a\", up to 3 times"),
    ];
    for (pattern, expected) in cases {
        let nodes = syntax::parse(pattern, Flags::default(), true);
        assert_eq!(nodes[0].phrase, expected, "{pattern}");
        assert_eq!(nodes[0].source, pattern);
    }
    let text = explanation("(?s).(?-s:.) (?x: a b # c\n)");
    assert!(text.contains("Any character <.>\n"), "{text}");
    assert!(
        text.contains("  Any character except a line feed <.>\n"),
        "{text}"
    );
    assert!(
        text.contains("  \"ab\" <ab>\n  Comment: c <# c>\n"),
        "{text}"
    );
    explanation(&"(".repeat(5_000));
    // The engine must agree with the explanation of a set that starts with hyphens.
    let found = spans("[--a]", Flags::default(), Engine::Linear, "-0Aa");
    assert_eq!(found, [[Some((0, 1))], [Some((3, 4))]]);
}

#[test]
fn patterns_with_slashes_are_recognized() {
    let recognition = Regex.recognize(Clip::Text(r"/^\d+$/gm")).unwrap();
    assert_eq!(recognition.confidence, Confidence::Likely);
    assert_eq!(
        recognition.description,
        "Regular expression with the flags gm"
    );
    for text in ["/usr/", "/* a */", "// a+/", "a+", "/a b/"] {
        assert_eq!(Regex.recognize(Clip::Text(text)), None, "{text}");
    }
    assert_eq!(Regex.receive(&"a".into()).unwrap().text("source"), "a");
}

#[test]
fn a_byte_order_mark_is_no_part_of_the_text() {
    let mark = "The text starts with a byte order mark. The result does not contain the mark.";
    for engine in [BACKTRACKING, LINEAR] {
        let input = input(r"^\w+", "\u{feff}key: value").with("replacement", "name");
        let report = run(&Regex, input.with_choice("engine", engine)).unwrap();
        let expected = [(Tone::Plain, "The text has 1 match."), (Tone::Plain, mark)];
        assert_eq!(notes(&report), expected);
        assert_eq!(rows(&report)[0][..4], ["1", "1", "1", "key"]);
        assert_eq!(report.first_text(), "name: value");
    }
}

#[test]
fn many_matches_have_a_limit_in_the_window() {
    let text = "a\n".repeat(20_000);
    let compiled = engine::compile("a", Flags::default(), Engine::Linear, text.len()).unwrap();
    let found = compiled.find(&Arc::from(text.as_str()), MINUTE, &Control::default());
    let found = found.unwrap();
    assert_eq!(found.matches.len(), 20_000);
    let report = run(&Regex, input("^a", &text).with("is_multiline", true)).unwrap();
    assert_eq!(rows(&report).len(), SHOWN_MATCHES);
}

#[test]
fn too_many_matches_stop_the_search() {
    let report = run(&Regex, input("a", &"a".repeat(1_000_001)));
    let report = report.unwrap();
    let notes = notes(&report);
    // The code of the tests is slow, so the limit for the time can also stop the search.
    assert!(notes[0].1.contains("The search stopped at line 1, column"));
    assert!(notes[1].1.starts_with("The search found "), "{notes:?}");
}
