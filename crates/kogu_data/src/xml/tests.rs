//! Tests for the reader, the writer, and the formatter of XML.

use kogu_tool::Control;

use super::{value::Changed, *};
use crate::{json, output::Style, value::sort_keys};

fn parse(source: &str) -> Tree<'_> {
    read(source, &Control::default()).unwrap_or_else(|problem| panic!("{problem:?}\n{source}"))
}

fn formatted(source: &str, style: Style) -> String {
    let text = format(&parse(source), style, false).output.text;
    let again = format(&parse(&text), style, false).output.text;
    assert_eq!(again, text, "a second run changes the text");
    text
}

fn as_json(source: &str) -> String {
    json::write(&to_node(&parse(source)).0, Style::Compact).text
}

#[test]
fn a_formatted_text_keeps_its_content() {
    let source = "<?xml version='1.0'?><!DOCTYPE a [<!ENTITY b \"x > y\"> <!-- ] > ' -->]>\r\n<?style a?><!-- top --><a  x = '1'\n y='\"'><b/><c>\n\n</c><d>one <i>two</i> <b>three</b></d><![CDATA[]]></a>";
    // The CDATA section makes all spaces of the root a part of the content.
    let expected = "<?xml version='1.0'?>\n<!DOCTYPE a [<!ENTITY b \"x > y\"> <!-- ] > ' -->]>\n<?style a?>\n<!-- top -->\n<a x=\"1\" y='\"'><b/><c>\n\n</c><d>one <i>two</i> <b>three</b></d><![CDATA[]]></a>\n";
    assert_eq!(formatted(source, Style::TWO), expected);

    let source = "<a><b>1</b>\n<n:c xmlns:n='urn:x'><n:d>&lt;&#65; </n:d></n:c><e></e><!--\n note --><f xml:space=\"preserve\">\n <g/>\n</f></a>";
    let expected = "<a>\n\t<b>1</b>\n\t<n:c xmlns:n=\"urn:x\">\n\t\t<n:d>&lt;&#65; </n:d>\n\t</n:c>\n\t<e></e>\n\t<!--\n note -->\n\t<f xml:space=\"preserve\">\n <g/>\n</f>\n</a>\n";
    assert_eq!(formatted(source, Style::Tab), expected);
    let compact = formatted(expected, Style::Compact);
    assert_eq!(
        compact,
        source.replace("</b>\n", "</b>").replace('\'', "\"")
    );
}

#[test]
fn a_space_in_a_line_can_be_a_part_of_a_sentence() {
    let source = "<p><b>a</b> <i>b</i></p>";
    let result = format(&parse(source), Style::TWO, false);
    assert_eq!(result.output.text, format!("{source}\n"));
    assert_eq!(result.kept_spaces, 1);
}

#[test]
fn the_attributes_can_have_an_order() {
    let tree = parse("<a c='1' b='2'>x<d f='' e=''/></a>");
    let text = format(&tree, Style::TWO, true).output.text;
    assert_eq!(text, "<a b=\"2\" c=\"1\">x<d e=\"\" f=\"\"/></a>\n");
}

#[test]
fn a_problem_tells_what_is_wrong() {
    let cases = [
        ("", "The content has no element.", ""),
        (
            "<a><b></a>",
            "The end tag of a is inside the element b.",
            "</a>",
        ),
        ("<a><b/>", "The element a has no end tag.", "<a"),
        ("<a/></b>", "The end tag of b has no start tag.", "</b>"),
        ("<a/><b/>", "The content has a second root element.", "<b"),
        ("<a/>値", "A text is outside the root element.", "値"),
        (
            "<a b=1/>",
            "The value of the attribute b has no quotes.",
            "b",
        ),
        ("<a b/>", "The attribute b has no value.", "b"),
        ("<a b='1' b='2'/>", "The attribute b occurs twice.", "b='2'"),
        (
            "<a b='1'c='2'/>",
            "A space is missing before this character.",
            "c",
        ),
        ("<a b='<'/>", "An attribute cannot contain the sign <.", "<"),
        ("<a b='1", "The value of the attribute b has no end.", "b"),
        ("<a", "The tag of a has no end.", "<a"),
        ("<a>1 < 2</a>", "The sign < does not start an element.", "<"),
        ("<a>b & c</a>", "The sign & needs an escape.", "&"),
        (
            "<a>&nbsp;</a>",
            "XML does not know the entity &nbsp;.",
            "&nbsp",
        ),
        ("<a>&#0;</a>", "XML does not know the entity &#0;.", "&#0"),
        (
            "<a>]]></a>",
            "The signs ]]> are not permitted in a text.",
            "]]>",
        ),
        (
            "<a>\u{1}</a>",
            "XML does not permit the character U+0001.",
            "\u{1}",
        ),
        ("<a><!-- b", "The comment has no end.", "<!--"),
        (
            "<a><!-- b -- c --></a>",
            "A comment of XML cannot contain two hyphens.",
            "--",
        ),
        (
            "<a><![CDATA[b</a>",
            "The CDATA section has no end.",
            "<![CDATA[",
        ),
        (
            "<a/><?xml version='1.0'?>",
            "The XML declaration is not at the start.",
            "<?xml version='1.0'?>",
        ),
        (
            "<!DOCTYPE a [<!ENTITY",
            "The document type has no end.",
            "<!DOCTYPE",
        ),
    ];
    for (source, message, place) in cases {
        let problem = read(source, &Control::default()).unwrap_err();
        assert_eq!(problem.message, message, "{source}");
        assert_eq!(&source[problem.place.unwrap()], place, "{source}");
        assert!(!problem.hint.is_empty());
    }
    let nested = "<a>".repeat(100_000);
    assert!(read(&nested, &Control::default()).is_err());
}

#[test]
fn an_entity_of_the_document_type_stays() {
    let source = "<!DOCTYPE a [<!ENTITY b SYSTEM \"file:///etc/passwd\">]><a>&b;&amp;</a>";
    assert_eq!(as_json(source), r#"{"a":"&b;&"}"#);
    assert_eq!(formatted(source, Style::Compact), source);
}

#[test]
fn an_element_becomes_a_value() {
    let source = "<?xml version='1.0'?><a x='1 &#x3042;'><b>1</b><c y='2'>t</c><b/><b><d>&lt;</d></b><!-- z --><e> </e>one<f><![CDATA[<g>]]> h</f> two </a>";
    assert_eq!(
        as_json(source),
        r##"{"a":{"@x":"1 あ","b":["1","",{"d":"<"}],"c":{"@y":"2","#text":"t"},"e":" ","f":"<g> h","#text":"one two"}}"##
    );
    let lost = to_node(&parse(source)).1;
    let expected = Lost {
        comments: 1,
        instructions: 0,
        mixed: 1,
        unordered: 1,
    };
    assert_eq!(lost, expected);
}

fn from_json(source: &str, style: Style) -> (String, Changed) {
    let json = json::read(source, &Control::default()).unwrap();
    let (output, changed) = write(&json.root, style);
    parse(&output.text);
    (output.text, changed)
}

#[test]
fn a_value_of_another_format_becomes_xml() {
    let source = r##"{"a":{"@x":"1\n\"","b":[1.10,true,[2,[]]],"c":"<&>\r","d":{"@e":1,"#text":"t"},"f":{}}}"##;
    let expected = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<a x=\"1&#10;&quot;\">\n  <b>1.10</b>\n  <b>true</b>\n  <b>\n    <item>2</item>\n    <item></item>\n  </b>\n  <c>&lt;&amp;&gt;&#13;</c>\n  <d e=\"1\">t</d>\n  <f/>\n</a>\n";
    let (text, changed) = from_json(source, Style::TWO);
    assert_eq!(text, expected);
    assert_eq!((changed.empty_lists, changed.nulls), (1, 0));

    let source = r#"[{"1 a":null,"":"\u0000","b":[]}]"#;
    let (text, changed) = from_json(source, Style::Compact);
    let expected = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><root><item><_1_a/><_>\u{fffd}</_></item></root>";
    assert_eq!(text, expected);
    let expected = Changed {
        nulls: 1,
        names: 2,
        empty_lists: 1,
        characters: 1,
    };
    assert_eq!(changed, expected);
}

#[test]
fn a_converted_xml_text_has_the_same_values() {
    let source = "<a x=\"1\"><b>1</b><b>2</b><c><d>3</d></c><e>f &amp; g</e></a>";
    let (node, _) = to_node(&parse(source));
    for style in [Style::TWO, Style::Compact] {
        let text = write(&node, style).0.text;
        let (mut again, _) = to_node(&parse(&text));
        let mut node = node.clone();
        sort_keys(&mut again);
        sort_keys(&mut node);
        let compact = |node| json::write(node, Style::Compact).text;
        assert_eq!(compact(&again), compact(&node));
    }
}

/// The expected values are the output of `xml.etree.ElementTree` of Python 3. The rule is in
/// section 3.3.3 of XML 1.0.
#[test]
fn only_a_break_without_an_escape_becomes_a_space() {
    for (source, expected) in [
        (r#"<r a="x&#10;y&#9;z"/>"#, r#"{"r":{"@a":"x\ny\tz"}}"#),
        ("<r a=\"x\ny\tz\r\nw\"/>", r#"{"r":{"@a":"x y z w"}}"#),
        ("<r a='x&#13;&#xA;y'/>", r#"{"r":{"@a":"x\r\ny"}}"#),
    ] {
        assert_eq!(as_json(source), expected, "{source}");
    }
    let source = r#"{"a":{"@b":"x\ny\tz"}}"#;
    let (text, _) = from_json(source, Style::Compact);
    assert_eq!(as_json(&text), source);
}

/// The reader of Python 3 accepts each expected text. It rejects the source names with the
/// error `unbound prefix`, or `not well-formed` for a name with two colons.
#[test]
fn a_prefix_needs_a_declaration() {
    for (source, expected, names) in [
        (r#"{"og:title":"x"}"#, "<og_title>x</og_title>", 1),
        (
            r#"{"a":{"@xmlns:b":"urn:b","@b:c":"1","b:d":{"b:e":"2"},"f:g":"3"}}"#,
            r#"<a xmlns:b="urn:b" b:c="1"><b:d><b:e>2</b:e></b:d><f_g>3</f_g></a>"#,
            1,
        ),
        (
            r#"{"b:a":{"@xmlns:b":"urn:b"}}"#,
            r#"<b:a xmlns:b="urn:b"/>"#,
            0,
        ),
        (
            r#"{"a":{"c":{"@xmlns:b":"urn:b","d":""},"b:e":""}}"#,
            r#"<a><c xmlns:b="urn:b"><d></d></c><b_e></b_e></a>"#,
            1,
        ),
        (
            r#"{"a":{"@xml:lang":"en","@xmlns":"urn:a","@h:i":"1"}}"#,
            r#"<a xml:lang="en" xmlns="urn:a" h_i="1"/>"#,
            1,
        ),
        (
            r#"{"a":{"@xmlns:b":"urn:b","b:c:d":"","b:1":"","b:":"",":b":""}}"#,
            r#"<a xmlns:b="urn:b"><b_c_d></b_c_d><b_1></b_1><b_></b_><_b></_b></a>"#,
            4,
        ),
        (
            r#"{"a":{"@xmlns:b":"","@b:c":"1","xmlns:d":""}}"#,
            r#"<a xmlns_b="" b_c="1"><xmlns_d></xmlns_d></a>"#,
            3,
        ),
        (
            r#"{"a":{"@b:c":"1","@b_c":"2"}}"#,
            r#"<a b_c="1" b_c_="2"/>"#,
            2,
        ),
    ] {
        let (text, changed) = from_json(source, Style::Compact);
        let text = text.split_once("?>").unwrap().1;
        assert_eq!(text, expected, "{source}");
        assert_eq!(changed.names, names, "{source}");
    }
}
