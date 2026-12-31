//! Tests for the language of jq.

use std::time::{Duration, Instant};

use kogu_tool::{Control, Problem};

use jaq_core::load::parse;

use super::{LIBRARY, guard::MAX_STEPS, run_with};
use crate::{json, output::Style, stack::with_large_stack};

const SHOP: &str = r#"{"items":[{"name":"Tea","price":4.50,"tags":["hot","leaf"]},
    {"name":"Cup","price":12,"tags":[]}],"order":12345678901234567890}"#;

fn filter_with(
    source: &str,
    query: &str,
    control: &Control,
    max_steps: usize,
) -> Result<String, Problem> {
    with_large_stack(|| {
        let root = json::read(source, &Control::default())?.root;
        let results = run_with(&root, query, control, max_steps)?;
        let texts = results.nodes.iter();
        let texts: Vec<_> = texts
            .map(|node| json::write(node, Style::Compact).text)
            .collect();
        Ok(texts.join(" "))
    })
}

fn filter(source: &str, query: &str) -> Result<String, Problem> {
    filter_with(source, query, &Control::default(), MAX_STEPS)
}

#[test]
fn a_filter_has_the_results_of_jq() {
    // The program jq 1.8.2 has the same results.
    for (source, query, expected) in [
        (r#"{"foo": 42, "bar": "x"}"#, ".foo", "42"),
        (r#"{"notfoo": true}"#, ".foo", "null"),
        (r#"["a","b","c","d","e"]"#, ".[2:4]", r#"["c","d"]"#),
        (r#"{"a": 1, "b": 1}"#, ".[]", "1 1"),
        (
            r#"{"user":"stedolan","titles":["JQ Primer", "More JQ"]}"#,
            "{user, title: .titles[]}",
            r#"{"user":"stedolan","title":"JQ Primer"} {"user":"stedolan","title":"More JQ"}"#,
        ),
        ("[[{\"a\":1}]]", ".. | .a?", "1"),
        ("[4,2,1,3]", "sort", "[1,2,3,4]"),
        (
            r#"["xml", "yaml", "json"]"#,
            r#". - ["xml", "yaml"]"#,
            r#"["json"]"#,
        ),
        (
            "[[1,2], \"string\", {\"a\":2}, null, -5]",
            ".[] | length",
            "2 6 1 0 5",
        ),
        (
            r#"{"abc": 1, "abcd": 2, "Foo": 3}"#,
            "keys",
            r#"["Foo","abc","abcd"]"#,
        ),
        ("[1,2,3]", "map(.+1)", "[2,3,4]"),
        (r#"{"a": null, "b": true}"#, "[paths]", r#"[["a"],["b"]]"#),
        ("[1,5,3,0,7]", "map(select(. >= 2))", "[5,3,7]"),
        (
            r#"[{"foo":1, "bar":10}, {"foo":3, "bar":100}, {"foo":1, "bar":1}]"#,
            "group_by(.foo)",
            r#"[[{"foo":1,"bar":10},{"foo":1,"bar":1}],[{"foo":3,"bar":100}]]"#,
        ),
        (
            "42",
            r#""The input was \(.), which is one less than \(.+1)""#,
            r#""The input was 42, which is one less than 43""#,
        ),
        (
            r#"{"a": 1, "b": 2}"#,
            "with_entries(.key |= \"KEY_\" + .)",
            r#"{"KEY_a":1,"KEY_b":2}"#,
        ),
        ("[1,2,3,4,5]", "reduce .[] as $item (0; . + $item)", "15"),
        (
            "[1,2,3,4,5]",
            "foreach .[] as $item (0; . + $item; [$item, .])",
            "[1,1] [2,3] [3,6] [4,10] [5,15]",
        ),
        ("0", "[.[]?, (try error(\"x\") catch .)]", r#"["x"]"#),
        ("1", "[limit(3; repeat(.*2))]", "[2,2,2]"),
        ("1", "[.,1]|until(.[0] < 1; [.[0] - 1, .[1] * 2])", "[0,2]"),
        (r#"{"a":[1,2]}"#, "path(.a[0])", r#"["a",0]"#),
        (
            "[[1,2],[10,20]]",
            ".[] as [$a, $b] | {a: $a, b: $b}",
            r#"{"a":1,"b":2} {"a":10,"b":20}"#,
        ),
        ("[1,null,2]", "[.[] | . // \"none\"]", r#"[1,"none",2]"#),
        (r#""test""#, r#"test("TE"; "i")"#, "true"),
        (r#""abc""#, "[match(\"b\").offset]", "[1]"),
        (r#""{\"a\":1.10}""#, "fromjson", r#"{"a":1.10}"#),
        ("[1]", "tojson", r#""[1]""#),
        ("null", "\"x\" * 3", "\"xxx\""),
        ("[1,[2]]", "@json, @text", r#""[1,[2]]" "[1,[2]]""#),
        (
            r#"["a\"b",1.5,null,true]"#,
            "@csv",
            r#""\"a\"\"b\",1.5,,true""#,
        ),
        (r#"["a\tb\\",1,null]"#, "@tsv", r#""a\\tb\\\\\t1\t""#),
        (
            "[3,1,2]",
            "del(.[0,2]), del(.[0], .[1]), toarray",
            "[1] [2] [3,1,2]",
        ),
        (
            "[3,1,2]",
            "to_entries[1], (map(tostring) | join(\"-\"))",
            r#"{"key":1,"value":1} "3-1-2""#,
        ),
        (
            "[3,1,2]",
            "label $f | .[] | if . > 2 then ., break $f else . end",
            "3",
        ),
        (
            "\"abba\"",
            "trimstr(\"a\"), gsub(\"b\"; \"c\")",
            r#""bb" "acca""#,
        ),
        ("1425599621", "todate", r#""2015-03-05T23:53:41Z""#),
    ] {
        assert_eq!(filter(source, query).unwrap(), expected, "{query}");
    }
}

#[test]
fn an_assignment_changes_the_value() {
    for (query, expected) in [
        (".a += 1", r#"{"a":2,"b":[3,4]}"#),
        (".a *= 5", r#"{"a":5,"b":[3,4]}"#),
        (".b[] += 1", r#"{"a":1,"b":[4,5]}"#),
        (".b[] |= . * 2", r#"{"a":1,"b":[6,8]}"#),
        (".b |= map(select(. > 3))", r#"{"a":1,"b":[4]}"#),
        ("del(.b[0])", r#"{"a":1,"b":[4]}"#),
        (".a = .b[1]", r#"{"a":4,"b":[3,4]}"#),
        ("def f: .b; f |= length", r#"{"a":1,"b":2}"#),
        ("(.. | numbers) |= -.", r#"{"a":-1,"b":[-3,-4]}"#),
        (".a //= 7 | .c //= 8", r#"{"a":1,"b":[3,4],"c":8}"#),
    ] {
        assert_eq!(
            filter(r#"{"a":1,"b":[3,4]}"#, query).unwrap(),
            expected,
            "{query}"
        );
    }
}

#[test]
fn a_number_keeps_its_digits() {
    let expected = "4.50 12 12345678901234567890";
    assert_eq!(filter(SHOP, ".items[].price, .order").unwrap(), expected);
    assert_eq!(
        filter("1", "4 / 2, 1 / 4, 1e300, nan").unwrap(),
        "2 0.25 1e300 null"
    );
}

#[test]
fn a_wrong_filter_has_a_place() {
    for (query, place, words) in [
        ("", 0..0, "ends before a term"),
        (".items[", 7..7, "closing bracket"),
        (".a | ", 5..5, "ends before a term"),
        (".a & .b", 3..4, "does not know"),
        ("mapp(.a)", 0..4, "no filter mapp with 1 argument"),
        (".a | $x", 5..7, "no variable $x"),
        (".a .b c", 6..7, "does not expect"),
        ("env", 0..3, "no filter env"),
        ("$ENV", 0..4, "no variable"),
        ("halt", 0..4, "no filter halt"),
        ("input", 0..5, "no filter input"),
        ("import \"a\" as a; .", 7..10, "does not expect"),
    ] {
        let problem = filter("{}", query).unwrap_err();
        assert!(
            problem.message.contains(words),
            "{query}: {}",
            problem.message
        );
        assert_eq!(problem.place, Some(place), "{query}: {}", problem.message);
        assert_eq!(problem.field, Some("query"), "{query}");
    }
}

#[test]
fn an_error_of_a_running_filter_has_its_text() {
    let problem = filter("{\"a\":1}", ".a.b").unwrap_err();
    assert_eq!(
        problem.message,
        "The filter failed: cannot index 1 with \"b\"."
    );
    let problem = filter("1", "error(\"no value.\")").unwrap_err();
    assert_eq!(problem.message, "The filter failed: no value.");
}

#[test]
fn a_filter_without_an_end_stops() {
    for (query, words) in [
        ("[repeat(.)]", "steps"),
        ("[range(0; infinite)]", "steps"),
        ("def f: f; f", "steps"),
        ("def f: [f]; f", "calls itself"),
        ("def f: 1 + f; f", "calls itself"),
        ("last(range(1e12))", "steps"),
        ("try repeat(error) catch .", ""),
        ("[.[]?, repeat(.)] | length", "steps"),
        ("\"ab\" * 1000000000000", "too large"),
        ("\"ab\" * 100000000", "too large"),
        ("100000000 * \"ab\"", "too large"),
        ("reduce range(100) as $i (\"a\"; . + .)", "too large"),
        ("reduce range(100) as $i (\"a\"; . += .)", "too large"),
        ("reduce range(100) as $i (10; . * .)", "too large"),
        (
            "reduce range(100) as $i (\"a\"; \"\\(.)\\(.)\")",
            "too large",
        ),
        ("reduce range(100) as $i ([]; [., .]) | tojson", "too large"),
        (
            "reduce range(100) as $i ([]; [., .]) | \"\\(.)\"",
            "too large",
        ),
        ("reduce range(100) as $i ([]; [., .])", "too large"),
        ("reduce range(1e6) as $i (null; [.])", "too large"),
        ("reduce range(1000) as $i (null; {a: .})", "levels"),
        ("(\"[\" * 1000000) | fromjson", "levels"),
    ] {
        let start = Instant::now();
        let control = Control::default();
        match filter_with("[1]", query, &control, 500_000) {
            Ok(result) => assert_eq!(words, "", "{query}: {result:.100}"),
            Err(problem) => assert!(
                problem.message.contains(words),
                "{query}: {}",
                problem.message
            ),
        }
        assert!(start.elapsed() < Duration::from_secs(9), "{query}");
    }
}

#[test]
fn the_definitions_of_the_crate_are_complete() {
    let definitions = parse(LIBRARY, |parser| parser.defs()).unwrap();
    assert!(
        definitions
            .iter()
            .any(|definition| definition.name == "@tsv")
    );
}

#[test]
fn a_canceled_filter_stops() {
    let control = Control::default();
    control.cancel();
    let problem = filter_with("1", "last(range(1e12))", &control, MAX_STEPS).unwrap_err();
    assert!(problem.is_canceled());
}

/// The limit finds a guard that visits the complete value at each step.
#[test]
fn a_filter_for_many_values_is_fast() {
    /// Without optimizations, each filter needs less than a second on an M2 Pro. A runner
    /// of GitHub is up to three times slower, and it runs other tests at the same time.
    const FAST: Duration = Duration::from_secs(5);
    for (count, query) in [
        (50_000, "reduce .[] as $x ({}; .[$x.k] += 1) | length"),
        (50_000, "map(select(.id > 10) | .k) | length"),
        (20_000, "[.. | numbers] | add"),
        (50_000, "group_by(.id % 7) | map(length) | add"),
        (
            10_000,
            "walk(if type == \"object\" then del(.k) else . end) | length",
        ),
    ] {
        let items: Vec<_> = (0..count)
            .map(|i| format!("{{\"id\":{i},\"k\":\"k{i}\"}}"))
            .collect();
        let source = format!("[{}]", items.join(","));
        let start = Instant::now();
        filter(&source, query).unwrap();
        assert!(start.elapsed() < FAST, "{query}: {:?}", start.elapsed());
    }
}
