//! Tests for the reader, the writer, and the formatter of TOML.

use kogu_tool::Control;

use super::*;
use crate::{
    json,
    output::Style,
    value::{Kind, Node},
};

fn parse(source: &str) -> Node {
    read(source, &Control::default()).unwrap_or_else(|problem| panic!("{problem:?}\n{source}"))
}

fn as_json(source: &str) -> String {
    json::write(&parse(source), Style::Compact).text
}

/// The source is from the specification, <https://toml.io/en/v1.0.0>. `python3` with
/// `tomllib` and `json` gives the same values.
const EXAMPLE: &str = r#"# This is a TOML document

title = "TOML Example"

[owner]
name = "Tom Preston-Werner"
dob = 1979-05-27T07:32:00-08:00

[database]
enabled = true
ports = [ 8000, 8001, 8002 ]
data = [ ["delta", "phi"], [3.14] ]
temp_targets = { cpu = 79.5, case = 72.0 }

[servers]

[servers.alpha]
ip = "192.0.2.1"
role = "frontend"

[servers.beta]
ip = "192.0.2.2"
role = "backend"
"#;
const EXAMPLE_JSON: &str = r#"{"title":"TOML Example","owner":{"name":"Tom Preston-Werner","dob":"1979-05-27T07:32:00-08:00"},"database":{"enabled":true,"ports":[8000,8001,8002],"data":[["delta","phi"],[3.14]],"temp_targets":{"cpu":79.5,"case":72.0}},"servers":{"alpha":{"ip":"192.0.2.1","role":"frontend"},"beta":{"ip":"192.0.2.2","role":"backend"}}}"#;

#[test]
fn the_values_have_the_digits_of_the_source() {
    assert_eq!(as_json(EXAMPLE), EXAMPLE_JSON);
    let source = "a = 1_000\nb = 0xDEAD_beef\nc = 0o17\nd = 0b11\ne = 1.10\nf = +5e+2_2\ng = -nan\nh = -0\ni.\"j k\".l = 1979-05-27\n[[m]]\nn = 1\n[[m]]\n[m.o]\np = '''\n\\a'''\n";
    let expected = r#"{"a":1000,"b":3735928559,"c":15,"d":3,"e":1.10,"f":5e+22,"g":"NaN","h":-0,"i":{"j k":{"l":"1979-05-27"}},"m":[{"n":1},{"o":{"p":"\\a"}}]}"#;
    assert_eq!(as_json(source), expected);
    assert_eq!(as_json(""), "{}");
}

#[test]
fn a_value_has_a_place() {
    let source = "a = \"値\"\nb = [1, 22]\n";
    let Kind::Map(members) = parse(source).kind else {
        panic!("the value is no map");
    };
    assert_eq!(&source[members[1].key_span.clone()], "b");
    let Kind::List(items) = &members[1].value.kind else {
        panic!("the value is no list");
    };
    assert_eq!(&source[items[1].span.clone()], "22");
}

#[test]
fn a_problem_has_a_place() {
    let cases = [
        ("a = 1\na = 2", 6..7),
        ("a = ", 3..5),
        ("a = b", 4..5),
        ("a = [1, 2", 4..10),
        ("[a\nb = 1", 0..4),
        ("値 = 1", 0..4),
        ("a = 1 b = 2", 5..9),
        ("a 1", 0..4),
        ("a = \"x", 4..7),
        ("a = {b = 1", 4..11),
        ("a = 01", 4..7),
        ("a = \"\\x\"", 4..8),
    ];
    for (source, places) in cases {
        let problem = read(source, &Control::default()).unwrap_err();
        let place = problem.place.unwrap();
        assert!(places.contains(&place.start), "{source}: {place:?}");
        println!("{source:?}: {} {place:?}", problem.message);
        assert!(problem.message.ends_with('.'), "{}", problem.message);
    }
    let nested = format!("a = {}1{}", "[".repeat(5000), "]".repeat(5000));
    let problem = read(&nested, &Control::default()).unwrap_err();
    assert_eq!(problem.message, "The TOML has more than 80 levels.");
}

fn formatted(source: &str, style: Style, sorts_keys: bool) -> String {
    let text = format(source, style, sorts_keys).unwrap().text;
    if !sorts_keys {
        assert_eq!(as_json(&text), as_json(source), "{source}\n=>\n{text}");
    }
    let again = format(&text, style, sorts_keys).unwrap().text;
    assert_eq!(again, text, "a second run changes the text");
    text
}

#[test]
fn a_formatted_text_keeps_the_comments_and_the_notation() {
    let source = "\n\n# head\n\n\n  # above\na=1_000# after\nb   =  'x'\n\n\n\nc . d = [1,2 ,3]\n[ t . u ] # header\nx = [ # open\n  1, # one\n  # two\n  2 # two after\n  # end\n]\n# table\n[[v]]\ny={a=1,b.c=[ ]}\n# last\n";
    let expected = "# head\n\n# above\na = 1_000 # after\nb = 'x'\n\nc.d = [1, 2, 3]\n\n[t.u] # header\nx = [ # open\n  1, # one\n  # two\n  2, # two after\n  # end\n]\n\n# table\n[[v]]\ny = { a = 1, b.c = [] }\n# last\n";
    assert_eq!(formatted(source, Style::TWO, false), expected);
    let compact = "a=1_000\nb='x'\nc.d=[1,2,3]\n[t.u]\nx=[1,2]\n[[v]]\ny={a=1,b.c=[]}\n";
    assert_eq!(formatted(source, Style::Compact, false), compact);
}

#[test]
fn a_long_list_has_a_line_for_each_element() {
    let items = ["\"aaaaaaaaaaaaaaaaaaaaaaaaaa\""; 3].join(",");
    let source = format!("a = [{items}]\nb = [\n1, 2]\n");
    let line = "\t\"aaaaaaaaaaaaaaaaaaaaaaaaaa\",\n".repeat(3);
    let expected = format!("a = [\n{line}]\nb = [\n\t1,\n\t2,\n]\n");
    assert_eq!(formatted(&source, Style::Tab, false), expected);
}

#[test]
fn sorted_keys_take_their_comments_with_them() {
    let source = "# license\n\n# about b\nb = 1\na = {d = 1, c = 2}\n[z]\nb = 1\n# about a\na = 2\n[y.x]\n[y]\nc = 1\n[[w]]\nb = 1\n[[w]]\na = 1\n";
    let expected = "# license\n\na = { c = 2, d = 1 }\n# about b\nb = 1\n\n[[w]]\nb = 1\n\n[[w]]\na = 1\n\n[y]\nc = 1\n\n[y.x]\n\n[z]\n# about a\na = 2\nb = 1\n";
    assert_eq!(formatted(source, Style::TWO, true), expected);
}

#[test]
fn a_value_of_another_format_becomes_toml() {
    let source = r#"{"a":{"b":{"c":1}},"d":"x\ny \"\"\" \\","e f":[1.10,{"g":true}],"h":[{"i":[]},{"j":{}}],"k":"\u0000\u007f","l":-9223372036854775808,"m":""}"#;
    let mut node = json::read(source, &Control::default()).unwrap().root;
    let mut adapted = Adapted::default();
    adapt(&mut node, &mut adapted);
    assert_eq!(adapted, Adapted::default());
    let Kind::Map(members) = &node.kind else {
        panic!("the value is no map");
    };
    let text = write(members, Style::TWO).text;
    let expected = "d = \"\"\"\nx\ny \\\"\\\"\\\" \\\\\"\"\"\n\"e f\" = [1.10, { g = true }]\nk = \"\\u0000\\u007f\"\nl = -9223372036854775808\nm = \"\"\n\n[a.b]\nc = 1\n\n[[h]]\ni = []\n\n[[h]]\n\n[h.j]\n";
    assert_eq!(text, expected);
    for style in [Style::TWO, Style::Compact] {
        let mut read = parse(&write(members, style).text);
        let mut node = node.clone();
        crate::value::sort_keys(&mut read);
        crate::value::sort_keys(&mut node);
        let compact = |node: &Node| json::write(node, Style::Compact).text;
        assert_eq!(compact(&read), compact(&node));
    }
}

#[test]
fn toml_has_no_null_and_no_long_numbers() {
    let source = r#"{"a":null,"b":[1,null],"c":9223372036854775808,"d":1e400}"#;
    let mut node = json::read(source, &Control::default()).unwrap().root;
    let mut adapted = Adapted::default();
    adapt(&mut node, &mut adapted);
    assert_eq!((adapted.nulls, adapted.long_numbers), (2, 1));
    let text = json::write(&node, Style::Compact).text;
    assert_eq!(text, r#"{"b":[1],"c":"9223372036854775808","d":1e400}"#);
}
