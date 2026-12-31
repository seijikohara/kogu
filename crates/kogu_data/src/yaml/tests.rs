//! Tests for the reader and the writer of YAML.

use kogu_tool::{Control, Problem};

use super::*;
use crate::{json, output::Style, value::Node};

fn values(source: &str) -> Result<(Vec<Node>, Traits), Problem> {
    let control = Control::default();
    resolve_all(&read(source, &control)?, &control)
}

/// Returns all documents as JSON, with a space between them.
fn as_json(source: &str) -> String {
    let documents: Vec<_> = values(source)
        .unwrap_or_else(|problem| panic!("{problem:?}\n{source}"))
        .0
        .iter()
        .map(|node| json::write(node, Style::Compact).text)
        .collect();
    documents.join(" ")
}

/// The expected values are the examples of the YAML specification 1.2.2, chapters 2 and 7.
#[test]
fn the_values_follow_the_specification() {
    let cases = [
        ("- a\n- 1\n- 1.50\n- ~\n-", r#"["a",1,1.50,null,null]"#),
        (
            "american:\n- Boston Red Sox\nnational:\n- Atlanta",
            r#"{"american":["Boston Red Sox"],"national":["Atlanta"]}"#,
        ),
        (
            "a: |\n  x\n   y\nb: >\n  x\n  y\n\n  z\nc: >-\n  x",
            r#"{"a":"x\n y\n","b":"x y\nz\n","c":"x"}"#,
        ),
        (
            "a: 'it''s'\nb: \"\\u263A\\x41\\n\"",
            r#"{"a":"it's","b":"☺A\n"}"#,
        ),
        ("{a: 1, b: [2, 3], c: }", r#"{"a":1,"b":[2,3],"c":null}"#),
        ("a: 1\n---\nb: 2\n...\n---\n- 3", r#"{"a":1} {"b":2} [3]"#),
        (
            "a: !!str 5\nb: !!int \"5\"\nc: ! 5\nd: !x 5",
            r#"{"a":"5","b":5,"c":"5","d":"5"}"#,
        ),
        (
            "1: a\ntrue: b\n? [1, 2]\n: c\n~: d",
            r#"{"1":"a","true":"b","[1,2]":"c","null":"d"}"#,
        ),
        ("a: plain\n  text", r#"{"a":"plain text"}"#),
        ("\u{feff}a: 1", r#"{"a":1}"#),
        ("--- # no value\n", "null"),
        ("# only a comment", ""),
        ("", ""),
    ];
    for (source, expected) in cases {
        assert_eq!(as_json(source), expected, "{source}");
    }
}

/// The order of the priority is from <https://yaml.org/type/merge.html>.
#[test]
fn a_merge_key_adds_the_missing_keys() {
    let source = "- &a {x: 1, y: 2}\n- &b {x: 0, r: 10}\n- <<: *a\n  r: 1\n- r: 2\n  <<: [*b, *a]\n- \"<<\": 1";
    assert_eq!(
        as_json(source),
        r#"[{"x":1,"y":2},{"x":0,"r":10},{"x":1,"y":2,"r":1},{"r":2,"x":0,"y":2},{"<<":1}]"#
    );
    assert_eq!(values(source).unwrap().1.aliases, 3);
    let problem = values("a: 1\n<<: 2").unwrap_err();
    assert_eq!(problem.place, Some(5..7));
}

#[test]
fn an_alias_is_a_copy_up_to_a_limit() {
    assert_eq!(
        as_json("a: &x [1]\nb: *x\nc: &x 2\nd: *x"),
        r#"{"a":[1],"b":[1],"c":2,"d":2}"#
    );
    let mut bomb = "a0: &a0 [x, x, x, x, x, x, x, x, x]\n".to_owned();
    for level in 1..12 {
        let aliases = vec![format!("*a{}", level - 1); 9].join(", ");
        bomb.push_str(&format!("a{level}: &a{level} [{aliases}]\n"));
    }
    let problem = values(&bomb).unwrap_err();
    assert_eq!(problem.message, "The aliases expand to too many values.");
    let mut chain = "- &a0 [x]\n".to_owned();
    for level in 1..1000 {
        chain.push_str(&format!("- &a{level} [*a{}]\n", level - 1));
    }
    assert!(values(&chain).unwrap_err().message.contains("levels"));
    let problem = values("&a [*a]").unwrap_err();
    assert_eq!(
        problem.message,
        "The alias is inside the value of its anchor."
    );
}

#[test]
fn a_repeated_key_keeps_its_last_value() {
    let (nodes, traits) = values("a: 1\nb: 2\n'a': 3").unwrap();
    assert_eq!(
        json::write(&nodes[0], Style::Compact).text,
        r#"{"a":3,"b":2}"#
    );
    assert_eq!(traits.duplicates[0].span, 10..13);
}

#[test]
fn a_problem_has_a_place() {
    let cases = [
        ("a: [1, 2", 0..9),
        ("a: 1\n\tb: 2", 5..6),
        ("a: \"x", 3..4),
        ("a: b: c", 4..5),
        ("a: *b", 3..4),
        ("値: @x", 5..6),
        ("a: 1\n b: 2", 6..8),
    ];
    for (source, places) in cases {
        let problem = values(source).unwrap_err();
        let place = problem.place.unwrap();
        assert!(places.contains(&place.start), "{source}: {place:?}");
        assert!(source.get(place).is_some(), "{source}");
        assert!(
            !problem.message.starts_with("The YAML is"),
            "{}",
            problem.message
        );
    }
}

fn format(source: &str, style: Style) -> String {
    let stream = read(source, &Control::default()).unwrap();
    write(&stream, style, source).text
}

/// Texts with all notations. A formatted text must have the same values as its source.
const SOURCES: &[&str] = &[
    "a: 1\nb:\n- x\n-   y: 1\n    z: 2\n- - 1\n  - 2\n",
    "a: |\n  x\n\n   y\n\nb: |-\n  x\nc: |+\n  x\n\n\nd: |2\n    x\n   y\n",
    "a: >\n  x\n  y\n\n  z\n    more\n  end\n\n\nb: >-\n\n  x\n  y\nc: >2\n    x\n  y\nd: >+\n  x\n\n",
    "- |\n x\n- >\n x\n y\n- |1\n  x\n- \"a\\x41 \\\n  b\"\n- 'it''s\n\n  b'\n- plain\n  text\n\n  more\n",
    "a: &x {b: 1, c: [1, 2, {d: ~}]}\ne: *x\n<<: *x\nf: &y !!str 5\ng: !!set {a, b}\nh: &z\n",
    "? [1, 2]\n: a\n? {b: c}\n: d\n? |\n  long\n: e\n? f\n",
    "&a x: 1\n*a : 2\n",
    "- {a: \"b, c\", 'd]': e}\n- [a b, http://example.com/]\n- {}\n- []\n- \n- ''\n- \"\"\n",
    "%YAML 1.2\n%TAG !e! tag:example.com,2026:\n---\n!e!a {b: 1}\n...\n---\nb\n--- |\n x\n...\n",
    "a: \"\"\nb:\nc: \u{a0}x\nd: \"\\u2028\"\n",
    "--- >\n x\n y\n--- [a, b]\n--- &r\na: 1\n",
    "a:\n  - b:\n      - c: |\n          text\n        d: 1\n",
    "{a: [1, 2, 3], bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb: [aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, {c: d}, e]}",
    "[a: 1, b: 2]",
    "# head\na: # on a\n  # above b\n  b: 1 # on b\n\n  # free\n\n  # above c\n  c: | # block\n    x # y\n  # end\nd:\n  # one\n  - 1\n  # two\n  - 2 # on two\n  - # on dash\n    e: 1\n# last\n",
    "a:\n  # c\n  5 # d\nb: [1, # one\n  2]\nc: { # open\n  d: 1\n  # close\n  }\n",
];

#[test]
fn a_formatted_text_has_the_same_values_and_comments() {
    for source in SOURCES {
        let expected = as_json(source);
        let comments = read(source, &Control::default()).unwrap().comments;
        for style in [Style::TWO, Style::Spaces(4), Style::Tab, Style::Compact] {
            let text = format(source, style);
            assert_eq!(as_json(&text), expected, "{source}\n=>\n{text}");
            assert_eq!(format(&text, style), text, "{source}");
            if style != Style::Compact {
                let stream = read(&text, &Control::default()).unwrap();
                assert_eq!(stream.comments, comments, "{source}\n=>\n{text}");
            }
        }
    }
}

#[test]
fn a_formatted_text_keeps_the_notation() {
    let source = SOURCES[14];
    let expected = "# head\na: # on a\n  # above b\n  b: 1 # on b\n\n  # free\n\n  # above c\n  c: | # block\n    x # y\n  # end\nd:\n  # one\n  - 1\n  # two\n  - 2 # on two\n  - # on dash\n    e: 1\n# last\n";
    assert_eq!(format(source, Style::TWO), expected);
    let source = "a:   'x'\n\n\n\nb:\n- 0x1F\n-   c: \"\\u0041\"\n    d: 1.10\n- >\n  one\n  two\n";
    let expected = "a: 'x'\n\nb:\n    - 0x1F\n    - c: \"\\u0041\"\n      d: 1.10\n    - >\n      one\n      two\n";
    assert_eq!(format(source, Style::Spaces(4)), expected);
    let source = "a: {b: 1}\nc:\n- d\n- \"e, f\"\n";
    assert_eq!(
        format(source, Style::Compact),
        "{a: {b: 1}, c: [d, \"e, f\"]}\n"
    );
}

/// The values are texts that YAML can read as another type or as a sign.
#[test]
fn a_value_of_another_format_stays_the_same() {
    let source = r##"{"a":["1","true","null","","a: b","- a","#","x\ny\n"," x\ny","\n","a\tb","\u0000","yes","2026-12-31",1.10,null,true,{},[],[[1],{"a b":2}],"a\r\nb","x\n\n"],"1":{"k: v":1},"":2,"a\nb":3}"##;
    let json = json::read(source, &Control::default()).unwrap();
    for style in [Style::TWO, Style::Spaces(4), Style::Compact] {
        let text = write(&from_nodes(std::slice::from_ref(&json.root)), style, "").text;
        let expected = json::write(&json.root, Style::Compact).text;
        assert_eq!(as_json(&text), expected, "{text}");
    }
}
