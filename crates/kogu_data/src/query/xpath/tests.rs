//! Tests for XPath.

use kogu_tool::{Control, Problem};

use super::{Answer, select};
use crate::xml;

const SHOP: &str = r#"<?xml version="1.0"?>
<shop xmlns:t="https://example.com/tax" xml:lang="en-GB">
  <!-- two items -->
  <item id="1" t:rate="20"><name>Tea</name><price>4.50</price></item>
  <item id="2"><name>Cup &amp; saucer</name><price>12</price><note>x<![CDATA[<y>]]>z</note></item>
  <t:total>16.5</t:total>
  <?print now?>
</shop>"#;

fn query(source: &str, query: &str) -> Result<String, Problem> {
    let control = Control::default();
    let tree = xml::read(source, &control)?;
    Ok(match select(&tree, query, &control)? {
        Answer::Value(text) => text,
        Answer::Nodes(nodes) => {
            let locations: Vec<_> = nodes.iter().map(|found| found.location).collect();
            assert_eq!(locations.len(), nodes.len());
            locations.join(" ")
        }
    })
}

fn texts(source: &str, query: &str) -> Vec<String> {
    let control = Control::default();
    let tree = xml::read(source, &control).unwrap();
    let Answer::Nodes(nodes) = select(&tree, query, &control).unwrap() else {
        panic!("the result has no nodes");
    };
    nodes.iter().map(|found| found.text).collect()
}

#[test]
fn a_path_finds_nodes() {
    // The program xmllint --xpath has the same number of nodes for the queries without a
    // prefix. Only //note/text() has more, because libxml2 separates the CDATA section.
    for (path, expected) in [
        ("/shop/item", "/shop/item[1] /shop/item[2]"),
        ("//item[2]/name", "/shop/item[2]/name"),
        ("//item[last()]", "/shop/item[2]"),
        ("//item[@id='1']/@id", "/shop/item[1]/@id"),
        ("//item[price > 5]/name", "/shop/item[2]/name"),
        (
            "//item[name = 'Tea' or note]",
            "/shop/item[1] /shop/item[2]",
        ),
        (
            "/shop/*[position() mod 2 = 1]",
            "/shop/item[1] /shop/t:total",
        ),
        ("//t:*", "/shop/t:total"),
        ("//@t:rate/..", "/shop/item[1]"),
        ("//note/text()", "/shop/item[2]/note/text()"),
        ("//comment()", "/shop/comment()"),
        (
            "//processing-instruction('print')",
            "/shop/processing-instruction('print')",
        ),
        (
            "//price/preceding-sibling::*[1]",
            "/shop/item[1]/name /shop/item[2]/name",
        ),
        ("//note/ancestor::*[1]", "/shop/item[2]"),
        (
            "//name/following::price",
            "/shop/item[1]/price /shop/item[2]/price",
        ),
        ("//t:total/preceding::item", "/shop/item[1] /shop/item[2]"),
        ("(//name | //price)[3]", "/shop/item[2]/name"),
        (
            "//note | //name[1] | //note",
            "/shop/item[1]/name /shop/item[2]/name /shop/item[2]/note",
        ),
        ("//missing", ""),
        ("/", "/"),
        ("item", ""),
        ("shop/item/self::item[@id=2]", "/shop/item[2]"),
        ("//*[not(*)][string-length() > 5]", "/shop/item[2]/name"),
    ] {
        assert_eq!(query(SHOP, path).unwrap(), expected, "{path}");
    }
}

#[test]
fn a_name_without_a_prefix_finds_the_default_namespace() {
    let source = "<a xmlns='https://example.com/a'><b/></a>";
    assert_eq!(query(source, "/a/b").unwrap(), "/a/b");
    let uri = "namespace-uri(/a/b)";
    assert_eq!(query(source, uri).unwrap(), "https://example.com/a");
    assert_eq!(query(source, "count(//@*)").unwrap(), "0");
}

#[test]
fn a_function_has_the_result_of_the_specification() {
    // The examples of sections 3.5, 4.2, 4.3, and 4.4.
    for (call, expected) in [
        ("substring-before('1999/04/01','/')", "1999"),
        ("substring-after('1999/04/01','/')", "04/01"),
        ("substring('12345', 2, 3)", "234"),
        ("substring('12345', 2)", "2345"),
        ("substring('12345', 1.5, 2.6)", "234"),
        ("substring('12345', 0, 3)", "12"),
        ("substring('12345', 0 div 0, 3)", ""),
        ("substring('12345', 1, 0 div 0)", ""),
        ("substring('12345', -42, 1 div 0)", "12345"),
        ("substring('12345', -1 div 0, 1 div 0)", ""),
        ("translate('bar','abc','ABC')", "BAr"),
        ("translate('--aaa--','abc-','ABC')", "AAA"),
        ("5 mod 2", "1"),
        ("5 mod -2", "1"),
        ("-5 mod 2", "-1"),
        ("-5 mod -2", "-1"),
        ("round(-2.5)", "-2"),
        ("round(2.5)", "3"),
        ("concat('a', 1, true())", "a1true"),
        ("normalize-space('  a \n b ')", "a b"),
        ("1 div 0", "Infinity"),
        ("number('x')", "NaN"),
        ("string(-0)", "0"),
        ("--1", "1"),
        ("3 > 2 > 1", "false"),
        ("1 + 2 * 3 - 4 div 2", "5"),
        ("'a' = 'a' and not(1 = 2)", "true"),
        ("string-length('名前😀')", "3"),
        ("count(//item)", "2"),
        ("sum(//price)", "16.5"),
        ("string(//item[1])", "Tea4.50"),
        ("name(//t:total)", "t:total"),
        ("local-name(//t:total)", "total"),
        ("namespace-uri(//t:total)", "https://example.com/tax"),
        ("boolean(//item[lang('en')])", "true"),
        ("//item/@id != 1", "true"),
        ("//item[1]/@id != '1'", "false"),
        ("//missing = 1", "false"),
        ("//missing = false()", "true"),
        ("10000000000000000000000", "10000000000000000000000"),
        (".5 + 1.", "1.5"),
    ] {
        assert_eq!(query(SHOP, call).unwrap(), expected, "{call}");
    }
}

/// `/usr/bin/xmllint --xpath` (libxml2) printed the results.
#[test]
fn an_order_compares_numbers() {
    let source = "<a><b>1</b><b>3</b></a>";
    for (comparison, expected) in [
        ("true() < 2", true),
        ("2 > true()", true),
        ("true() <= 1", true),
        ("false() >= 0", true),
        ("true() > '0'", true),
        // A text that is not a number gives NaN.
        ("'' < true()", false),
        ("'a' < true()", false),
        // Nodes and a truth value compare as two truth values.
        ("/a/b < true()", false),
        ("/a/b >= true()", true),
        ("/a/c < true()", true),
        ("true() > /a/c", true),
        ("/a/b > 2", true),
        ("/a/b > 3", false),
        // An equality with a truth value compares two truth values.
        ("2 = true()", true),
        ("'a' = true()", true),
    ] {
        let result = query(source, comparison).unwrap();
        assert_eq!(result, expected.to_string(), "{comparison}");
    }
}

#[test]
fn a_match_has_the_text_of_the_source() {
    assert_eq!(
        texts(SHOP, "//name"),
        ["<name>Tea</name>", "<name>Cup &amp; saucer</name>"]
    );
    assert_eq!(texts(SHOP, "//name/text()"), ["Tea", "Cup & saucer"]);
    assert_eq!(texts(SHOP, "//note/text()"), ["x<y>z"]);
    assert_eq!(texts(SHOP, "//@id"), ["1", "2"]);
    assert_eq!(texts(SHOP, "//comment()"), ["<!-- two items -->"]);
    assert_eq!(texts("<a/>", "/"), ["<a/>"]);
}

#[test]
fn a_wrong_query_has_a_place() {
    for (path, place, words) in [
        ("", 0..0, "ends before a path"),
        ("//item[", 7..7, "ends before a path"),
        ("//item[1", 8..8, "ends before ]"),
        ("//item]", 6..7, "an operator or the end"),
        ("//item/", 7..7, "a name"),
        ("'a", 0..2, "closing quote"),
        ("a # b", 2..3, "no sign #"),
        ("matches(., 'a')", 0..7, "no XPath function matches"),
        ("count()", 0..5, "wrong number"),
        ("$a", 0..2, "variable"),
        ("child::a/namespace::b", 9..18, "no axis namespace"),
    ] {
        let problem = query(SHOP, path).unwrap_err();
        assert!(
            problem.message.contains(words),
            "{path}: {}",
            problem.message
        );
        assert_eq!(problem.place, Some(place), "{path}");
        assert_eq!(problem.field, Some("query"), "{path}");
    }
    assert!(query(SHOP, "count(1)").is_err());
    assert!(query(SHOP, "'a' | //item").is_err());
    let deep = format!("{}1{}", "(".repeat(4_000), ")".repeat(4_000));
    assert!(query(SHOP, &deep).unwrap_err().message.contains("brackets"));
}

/// The program xmllint --xpath has the same result.
#[test]
fn an_attribute_has_its_normal_value() {
    let source = "<a b='x\ny&#10;z'/>";
    assert_eq!(query(source, "string(/a/@b)").unwrap(), "x y\nz");
    assert_eq!(texts(source, "/a/@b"), ["x y\nz"]);
}

/// Many nodes with a common result must need neither the memory for each of them, nor more
/// than linear time. The program xmllint --xpath has the same counts for a shorter text.
#[test]
fn a_node_with_many_contexts_counts_once() {
    let source = format!("<r>{}</r>", "<i>1</i>".repeat(20_000));
    for (path, expected) in [
        ("//i/following-sibling::i", "19999"),
        ("//i/preceding-sibling::i", "19999"),
        ("//i/following-sibling::i[1]", "19999"),
        ("//i/preceding-sibling::*[1]", "19999"),
        ("//*/following::*", "19999"),
        ("//*/preceding::*", "19999"),
        ("//i/ancestor::*", "1"),
        ("//text()/ancestor-or-self::node()", "40002"),
        ("//node()//node()", "40000"),
    ] {
        assert_eq!(
            query(&source, &format!("count({path})")).unwrap(),
            expected,
            "{path}"
        );
    }
}

/// The nodes before a node do not contain its ancestors, so each context can add nodes.
#[test]
fn each_direction_joins_the_nodes_of_all_contexts() {
    let source = "<r><a><b/><c/></a><c/><d><b/><c><b/></c></d></r>";
    for (path, expected) in [
        ("//c/preceding::*", "/r/a /r/a/b /r/a/c /r/c /r/d/b"),
        (
            "//b/following::*",
            "/r/a/c /r/c /r/d /r/d/b /r/d/c /r/d/c/b",
        ),
        ("//c/ancestor::*", "/r /r/a /r/d"),
        ("//*/descendant::b", "/r/a/b /r/d/b /r/d/c/b"),
        (
            "//b/preceding-sibling::* | //b/following-sibling::*",
            "/r/a/c /r/d/c",
        ),
        ("//*/following-sibling::*", "/r/a/c /r/c /r/d /r/d/c"),
        ("//*/preceding-sibling::*", "/r/a /r/a/b /r/c /r/d/b"),
        ("//c/preceding::*[1]", "/r/a/b /r/a/c /r/d/b"),
        ("//b/following::*[2]", "/r/c /r/d/c/b"),
    ] {
        assert_eq!(query(source, path).unwrap(), expected, "{path}");
    }
}

#[test]
fn a_query_has_a_limit() {
    let source = format!("<r>{}</r>", "<i>1</i>".repeat(20_000));
    for path in [
        "//i[count(preceding-sibling::i) mod 2 = 0]",
        "//i/following-sibling::i[last()]",
        "//i[contains(/, 'x')]",
        "//i[following-sibling::i < 0]",
        "//i < //i",
    ] {
        let problem = query(&source, path).unwrap_err();
        assert!(
            problem.message.contains("too many nodes"),
            "{path}: {problem:?}"
        );
        assert_eq!(problem.field, Some("query"));
        assert!(!problem.hint.is_empty());
    }
}

/// The program `xmllint --xpath` has the same result for each condition.
#[test]
fn a_condition_needs_only_the_first_match() {
    let source = "<r><a x='1'><b/><c>2</c></a><a x='2'><b y='1'>3</b></a>\
                  <a x='1'><c>2</c><c>4</c></a><a/></r>";
    for (condition, expected) in [
        ("@x = following-sibling::a/@x", &[1][..]),
        ("@x != following-sibling::a/@x", &[1, 2]),
        ("following-sibling::a/@x = @x", &[1]),
        ("c = preceding::c", &[3]),
        ("not(following-sibling::a[@x])", &[3, 4]),
        ("c = 2", &[1, 3]),
        ("c != 2", &[3]),
        ("c = true()", &[1, 3]),
        ("@x = false()", &[4]),
        ("c = '4'", &[3]),
        ("c != '2'", &[3]),
        ("b != 1", &[1, 2]),
        ("following-sibling::a[2]", &[1, 2]),
        ("following-sibling::a[last()]/c", &[]),
        ("following-sibling::a[position() = 2]/b", &[]),
        ("following-sibling::a[count(c)]", &[1]),
        ("(b | c) = following::c", &[1]),
        (".//@y or @x = 1 and c", &[1, 2, 3]),
        ("b/ancestor::*/following-sibling::a/c", &[1, 2]),
        ("self::a/child::c/parent::a/@x = 1", &[1, 3]),
        ("c = c", &[1, 3]),
        ("c != c", &[3]),
        ("boolean(following-sibling::a[@x=1])", &[1, 2]),
        ("count(c)", &[1]),
        ("c[following-sibling::c] = 2", &[3]),
        ("//b/@y = @x", &[1, 3]),
        ("'x'", &[1, 2, 3, 4]),
        ("string(@x)", &[1, 2, 3]),
        ("c/preceding-sibling::*/@y != c", &[]),
        ("(following-sibling::a)[2]/c", &[1]),
        ("following-sibling::a/c[2]", &[1, 2]),
        ("missing != following::c", &[]),
    ] {
        let expected: Vec<_> = expected.iter().map(|n| format!("/r/a[{n}]")).collect();
        let found = query(source, &format!("/r/a[{condition}]")).unwrap();
        assert_eq!(found, expected.join(" "), "{condition}");
    }
}

/// The program `xmllint --xpath` has the same counts, for some queries with a shorter text.
#[test]
fn a_condition_about_many_siblings_ends() {
    let same = format!("<r>{}</r>", "<i>1</i>".repeat(8_000));
    let repeated: String = (0..8_000)
        .map(|n| format!("<i id='{}'/>", n % 100))
        .collect();
    let repeated = format!("<r>{repeated}</r>");
    for (source, path, expected) in [
        (
            &repeated,
            "//i[not(@id = preceding-sibling::i/@id)]/@id",
            "100",
        ),
        (&repeated, "//i[preceding-sibling::i/@id = @id]", "7900"),
        (&repeated, "//i[@id != following::i/@id]", "7999"),
        (&same, "//i[following-sibling::i]", "7999"),
        (&same, "//i[not(following-sibling::i)]", "1"),
        (&same, "//i[boolean(preceding::text())]", "7999"),
        (
            &same,
            "//i[preceding-sibling::i and not(following-sibling::i)]",
            "1",
        ),
        (&same, "//i[//i = 1]", "8000"),
        (&same, "//i[following-sibling::i[. = 1]]", "7999"),
    ] {
        let found = query(source, &format!("count({path})"));
        assert_eq!(found.as_deref(), Ok(expected), "{path}");
    }
}

/// Each step without a predicate needs only a small part of the stack.
#[test]
fn a_condition_can_have_many_steps() {
    let steps = "/.".repeat(100_000);
    assert_eq!(query("<a/>", &format!("/a[.{steps}]")).unwrap(), "/a");
}
