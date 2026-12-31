//! Tests for the mode Compare.

use kogu_tool::{Input, Part, Report, Tone};

use super::{notes, run};

fn compare(left: &str, right: &str) -> Report {
    run(Input::new("compare")
        .with("source", left)
        .with("other", right))
    .unwrap()
}

fn rows(report: &Report) -> Vec<String> {
    let table = report.parts.iter().find_map(|part| match part {
        Part::Table(table) => Some(table),
        _ => None,
    });
    let rows = table.into_iter().flat_map(|table| &table.rows);
    rows.map(|row| {
        let texts: Vec<_> = row.iter().map(|cell| cell.text.as_str()).collect();
        texts.join(" ")
    })
    .collect()
}

#[test]
fn all_formats_can_have_the_same_values() {
    let texts = [
        r#"{"shop":{"open":"2026-12-31","items":["1","x"]}}"#,
        "shop:\n  items: ['1', x]\n  open: 2026-12-31\n",
        "[shop]\nitems = [\"1\", \"x\"]\nopen = 2026-12-31\n",
        "<shop><open>2026-12-31</open><items>1</items><items>x</items></shop>",
    ];
    for left in texts {
        for right in texts {
            let report = compare(left, right);
            assert_eq!(report.parts.len(), notes(&report).len(), "{left} {right}");
            assert_eq!(notes(&report)[0].0, Tone::Good, "{left} {right}");
        }
    }
}

#[test]
fn a_table_shows_the_differences() {
    let report = compare(
        "{\"a\":1,\"b\":[1.10],\"c\":0}",
        "a: 2\nb: [1.1, 3]\nd: x\n",
    );
    let expected = [
        "$.a 1 2 Changed",
        "$.b[1]  3 Added",
        "$.c 0  Removed",
        "$.d  \"x\" Added",
    ];
    assert_eq!(rows(&report), expected);
    let expected = (
        Tone::Caution,
        "4 differences: 1 changed, 2 added, 1 removed.",
    );
    assert_eq!(notes(&report)[0], expected);
}

#[test]
fn a_problem_of_the_second_content_belongs_to_its_field() {
    for right in ["{\"a\":}", "no format", "<a>"] {
        let input = Input::new("compare")
            .with("source", "{}")
            .with("other", right);
        let problem = run(input).unwrap_err();
        assert_eq!(problem.field, Some("other"), "{right}");
    }
    let input = Input::new("compare")
        .with("source", "[1")
        .with("other", "[1]");
    assert_eq!(run(input).unwrap_err().field, Some("source"));
}

#[test]
fn a_repeated_key_has_a_sentence_with_its_side() {
    let report = compare("{\"a\":1}", "{\"a\":2,\"a\":1}");
    let notes = notes(&report);
    assert_eq!(notes[0].0, Tone::Caution);
    assert!(
        notes[0]
            .1
            .starts_with("On the right: The key a occurs again")
    );
}

const SAME: &str = "Both contents have the same values.";

/// The order of the elements and the place of a text are a part of XML. The places are XPath,
/// and `xmllint --xpath` finds the same nodes.
#[test]
fn xml_has_an_order() {
    for (left, right, expected) in [
        (
            "<r><b/><c/><b/></r>",
            "<r><b/><b/><c/></r>",
            vec!["/r/c[1] <c/>  Removed", "/r/c[1]  <c/> Added"],
        ),
        (
            "<p>a<b/>c</p>",
            "<p>a c<b/></p>",
            vec![
                "/p/text()[1] \"a\" \"a c\" Changed",
                "/p/text()[2] \"c\"  Removed",
            ],
        ),
        (
            "<p x=\"1\"> </p>",
            "<p x=\"1\"/>",
            vec!["/p/text()[1] \" \"  Removed"],
        ),
        (
            "<a><b x='1' y='2'/></a>",
            "<a><b y='3' z=''/></a>",
            vec![
                "/a/b[1]/@x \"1\"  Removed",
                "/a/b[1]/@y \"2\" \"3\" Changed",
                "/a/b[1]/@z  \"\" Added",
            ],
        ),
        (
            "<r><a/><b>1</b><c/></r>",
            "<r><b>2</b><c/></r>",
            vec![
                "/r/a[1] <a/>  Removed",
                "/r/b[1]/text()[1] \"1\" \"2\" Changed",
            ],
        ),
        ("<a/>", "<b/>", vec!["/a <a/> <b/> Changed"]),
        (
            "<p><b/> <i/></p>",
            "<p><b/><i/></p>",
            vec!["/p/text()[1] \" \"  Removed"],
        ),
        (
            "<p xml:space='preserve'><q>\n<b/></q></p>",
            "<p xml:space='preserve'><q><b/></q></p>",
            vec!["/p/q[1]/text()[1] \"\\n\"  Removed"],
        ),
        (
            "<p>a<!-- x -->b<c/>d</p>",
            "<p>ab<c/>e</p>",
            vec!["/p/text()[3] \"d\" \"e\" Changed"],
        ),
        (
            "<a>1</a>",
            "<a>1.0</a>",
            vec!["/a/text()[1] \"1\" \"1.0\" Changed"],
        ),
    ] {
        let report = compare(left, right);
        assert_eq!(rows(&report), expected, "{left} {right}");
        assert_eq!(notes(&report)[0].0, Tone::Caution);
    }
}

#[test]
fn xml_without_a_difference_is_the_same() {
    for (left, right) in [
        ("<a x='1' y='2'/>", "<a y=\"2\" x=\"1\"></a>"),
        (
            "<a><b/><c>x</c></a>",
            "<a>\n  <b/>\r\n  <!-- d -->\n  <c>x</c>\n</a>",
        ),
        ("<a>x &amp; y</a>", "<a><![CDATA[x & ]]>y</a>"),
        ("<a>b<!-- c -->d</a>", "<?xml version='1.0'?><a>bd</a>"),
        ("<a b='1&#10;2'/>", "<a b='1&#xA;2'/>"),
    ] {
        assert_eq!(notes(&compare(left, right)), [(Tone::Good, SAME)], "{left}");
    }
    let report = compare("<a b='1&#10;2'/>", "<a b='1\n2'/>");
    assert_eq!(rows(&report), ["/a/@b \"1\\n2\" \"1 2\" Changed"]);
}

/// `xmllint --noent` shows another text for the entity `e` of the two texts, so the values can
/// be different.
#[test]
fn xml_with_other_declarations_or_instructions_has_a_caution() {
    const PARTLY: &str = "The compared values are the same, but other parts of the contents are \
                          different.";
    const TYPES: &str = "The document type declarations are different. The comparison ignores \
                         them, so an entity can have another text.";
    const INSTRUCTIONS: &str =
        "The processing instructions are different. The comparison ignores them.";
    for (left, right, expected) in [
        (
            "<!DOCTYPE r [<!ENTITY e \"1\">]><r>&e;</r>",
            "<!DOCTYPE r [<!ENTITY e \"2\">]><r>&e;</r>",
            &[TYPES][..],
        ),
        (
            "<!DOCTYPE r [<!ATTLIST r a CDATA '1'>]><r/>",
            "<r/>",
            &[TYPES],
        ),
        (
            "<!DOCTYPE r SYSTEM 'a.dtd'><r/>",
            "<!DOCTYPE r SYSTEM 'b.dtd'><r/>",
            &[TYPES],
        ),
        (
            "<?xml-stylesheet href=\"a\"?><r/>",
            "<?xml-stylesheet href=\"b\"?><r/>",
            &[INSTRUCTIONS],
        ),
        ("<r><?a?><?b?></r>", "<r><?b?><?a?></r>", &[INSTRUCTIONS]),
        (
            "<!DOCTYPE r []><r/>",
            "<r><?a?></r>",
            &[TYPES, INSTRUCTIONS],
        ),
    ] {
        let mut expected: Vec<_> = expected.iter().map(|text| (Tone::Caution, *text)).collect();
        // The other differences keep their conclusion.
        let changed = compare(left, &right.replace("<r", "<r z='1'"));
        assert_eq!(notes(&changed)[1..], expected, "{left} {right}");
        assert_eq!(rows(&changed).len(), 1);
        expected.insert(0, (Tone::Caution, PARTLY));
        assert_eq!(notes(&compare(left, right)), expected, "{left} {right}");
    }
    for (left, right) in [
        (
            "<!DOCTYPE r [\n<!ENTITY e '1'>]><?a b?><r>&e;</r>",
            "<?xml version='1.0'?>\n<!DOCTYPE  r  [\r\n<!ENTITY e '1'>] ><r>&e;<?a  b ?></r>",
        ),
        ("<!DOCTYPE r><r/>", "<r/>"),
    ] {
        assert_eq!(notes(&compare(left, right)), [(Tone::Good, SAME)], "{left}");
    }
}

#[test]
fn a_comparison_with_another_format_tells_what_it_ignores() {
    let order = "On the left: 1 element has elements with different names in a mixed order. The \
                 comparison ignores the order.";
    let mixed = "On the right: 1 element has a text between other elements. The comparison \
                 ignores the place of the text.";
    let report = compare("<r><b/><c/><b/></r>", r#"{"r":{"b":["",""],"c":""}}"#);
    assert!(
        notes(&report).contains(&(Tone::Caution, order)),
        "{report:?}"
    );
    let report = compare(r##"{"p":{"b":"","#text":"a c"}}"##, "<p>a<b/>c</p>");
    assert!(
        notes(&report).contains(&(Tone::Caution, mixed)),
        "{report:?}"
    );
    let report = compare("<r><b/><b/><c/></r>", r#"{"r":{"b":["",""],"c":""}}"#);
    let notes = notes(&report);
    assert!(notes.iter().all(|(tone, _)| *tone != Tone::Caution));
}

/// Many differences and a long list must not need more than linear time.
#[test]
fn a_long_xml_text_ends() {
    let list = |name: &str| format!("<r>{}</r>", format!("<{name}>1</{name}>").repeat(20_000));
    let report = compare(&list("a"), &list("b"));
    assert_eq!(notes(&report)[0].1, "20,000 differences: 20,000 changed.");
}
