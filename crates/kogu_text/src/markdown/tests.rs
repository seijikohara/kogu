use std::fs;

use kogu_tool::testing::run;

use super::*;

fn converted(to: &'static str, source: &str) -> Report {
    let input = Input::new("").with("source", source).with_choice("to", to);
    run(&Markdown, input).unwrap()
}

fn notes(report: &Report) -> Vec<&str> {
    let notes = report.parts.iter().filter_map(|part| match part {
        Part::Note(note) => Some(note.text.as_str()),
        _ => None,
    });
    notes.collect()
}

fn html(source: &str) -> String {
    converted(HTML, source).first_text().to_owned()
}

/// The sources and the results are examples in the specification of GitHub Flavored
/// Markdown 0.29. The headings also have an anchor.
#[test]
fn the_html_follows_the_specification_of_github() {
    let examples = [
        (
            "| foo | bar |\n| --- | --- |\n| baz | bim |\n",
            "<table>\n<thead>\n<tr>\n<th>foo</th>\n<th>bar</th>\n</tr>\n</thead>\n<tbody>\n\
             <tr>\n<td>baz</td>\n<td>bim</td>\n</tr>\n</tbody>\n</table>\n",
        ),
        (
            "~~Hi~~ Hello, ~there~ world!\n",
            "<p><del>Hi</del> Hello, <del>there</del> world!</p>\n",
        ),
        ("***\n---\n___\n", "<hr>\n<hr>\n<hr>\n"),
        (
            "www.commonmark.org\n",
            "<p><a href=\"http://www.commonmark.org\">www.commonmark.org</a></p>\n",
        ),
        ("# foo\n", "<h1 id=\"foo\">foo</h1>\n"),
    ];
    for (source, expected) in examples {
        let report = converted(HTML, source);
        assert_eq!(report.first_text(), expected, "{source}");
        assert!(notes(&report).is_empty(), "{:?}", notes(&report));
    }
}

/// The rules for the HTML keep all parts that the parser creates.
#[test]
fn ordinary_markdown_loses_nothing() {
    let source = "# A\n\n- [x] done\n- [ ] open\n\nText[^n] and [^n].\n\n\
                  | a | b |\n| :-: | --: |\n| 1 | 2 |\n\n3. x\n4. y\n\n```rust\nfn a() {}\n```\n\n\
                  > [!NOTE]\n> Read.\n\n![alt](https://example.com/a.png \"t\")\n\n\
                  <details open><summary>S</summary>D</details>\n\n<kbd>K</kbd> <!-- c -->\n\n\
                  [^n]: The note.\n";
    let report = converted(HTML, source);
    assert!(notes(&report).is_empty(), "{:?}", notes(&report));
    let html = report.first_text();
    for expected in [
        "type=\"checkbox\"",
        "checked=\"\"",
        "disabled=\"\"",
        "align=\"center\"",
        "<ol start=\"3\">",
        "id=\"a\"",
        "href=\"#fn-n\"",
        "id=\"fn-n\"",
        "<pre lang=\"rust\">",
        "markdown-alert-note",
        "<summary>",
        "title=\"t\"",
    ] {
        assert!(html.contains(expected), "{expected}\n{html}");
    }
}

#[test]
fn the_html_contains_no_dangerous_part() {
    let source = "<script>alert('<b onfocus=1>')</script>\n\n\
                  <p onclick=\"a()\">text</p>\n\n\
                  [link](javascript:alert(1)) [data](data:text/html,x)\n\n\
                  <iframe src=\"https://example.com\"></iframe>\n\n\
                  <img src=x onerror=alert(1)>\n\n<a href=\" java\nscript:alert(1)\">x</a>\n";
    let report = converted(HTML, source);
    let html = report.first_text();
    for part in ["script", "alert", "onclick", "onerror", "iframe", "data:"] {
        assert!(!html.contains(part), "{part}\n{html}");
    }
    assert!(html.contains("<p>text</p>") && html.contains("<img src=\"x\">"));
    let expected = "The HTML does not contain unsafe or unknown parts: \
                    <iframe>, <script>, href, onerror, and onclick.";
    assert_eq!(notes(&report), [expected]);
}

/// Dangerous HTML in a code block is text.
#[test]
fn code_stays_in_the_html() {
    let report = converted(HTML, "`<script>`\n\n```html\n<b onclick=\"a\">\n```\n");
    assert!(notes(&report).is_empty());
    assert!(report.first_text().contains("&lt;script&gt;"));
    assert!(report.first_text().contains("&lt;b onclick="));
}

#[test]
fn a_note_names_only_the_first_removed_parts() {
    let source: String = (10..30).map(|n| format!("<x-{n}>a</x-{n}>\n\n")).collect();
    let report = converted(HTML, &source);
    let [note] = notes(&report)[..] else {
        panic!("{report:?}");
    };
    assert!(note.ends_with("<x-17>, and 12 more."), "{note}");
}

#[test]
fn the_plain_text_has_no_signs() {
    let source = "# Title\n\nA **bold** `code` [link](https://example.com/a), \
                  <https://example.com>, and [here](#title).\nNext ![photo](p.png)\n\n\
                  - one\n- two\n  1. a\n  1. b\n- [x] done\n- [ ] open\n\n\
                  | a | 値 |\n| - | - |\n| 1 | 2 |\n\n```\nx = 1\n```\n\n> quote[^1]\n\n\
                  <b>raw</b>\n\n---\n\nend\n\n[^1]: note\n";
    let expected = "Title\n\nA bold code link (https://example.com/a), \
                    https://example.com, and here.\nNext photo\n\n\
                    - one\n- two\n  1. a\n  2. b\n[x] done\n[ ] open\n\n\
                    a\t値\n1\t2\n\nx = 1\n\nquote[1]\n\nraw\n\nend\n\n[1] note\n";
    assert_eq!(converted(PLAIN, source).first_text(), expected);
}

/// The anchors are the anchors on GitHub: lower case, no signs, hyphens for spaces, and
/// numbers for repeated headings.
#[test]
fn the_table_of_contents_links_to_the_headings() {
    let source = "## Getting Started!\n\n### `a` [b](c) & d\n\n設定\n---\n\n\
                  ## Getting Started!\n\n#### Snake_case [x]\n";
    let expected = "- [Getting Started!](#getting-started)\n  - [a b \\& d](#a-b--d)\n\
                    - [設定](#設定)\n- [Getting Started!](#getting-started-1)\n    \
                    - [Snake\\_case \\[x\\]](#snake_case-x)\n";
    let report = converted(CONTENTS, source);
    assert_eq!(report.first_text(), expected);
    // The HTML has the same anchors.
    let html = html(source);
    for anchor in [
        "getting-started",
        "a-b--d",
        "getting-started-1",
        "snake_case-x",
    ] {
        assert!(
            html.contains(&format!("id=\"{anchor}\"")),
            "{anchor}\n{html}"
        );
    }
    let report = converted(CONTENTS, "text\n");
    assert_eq!(notes(&report), ["The source has no heading."]);
}

#[test]
fn the_preview_contains_the_source_without_metadata() {
    let source = "\u{feff}---\r\ntitle: A\r\n---\r\n\r\n# 見出し\r\n\r\nfive words are in here\r\n";
    let report = converted(PREVIEW, source);
    let [
        Part::Note(mark),
        Part::Note(_),
        Part::Markdown(text),
        Part::Facts(_),
    ] = &report.parts[..]
    else {
        panic!("{report:?}");
    };
    assert_eq!(
        mark.text,
        "The text starts with a byte order mark. The result does not contain the mark."
    );
    assert!(!text.contains("title"), "{text:?}");
    assert!(text.contains("# 見出し"), "{text:?}");
    assert_eq!(report.fact("Headings"), Some("1"));
    let html = html(source);
    assert!(
        html.starts_with("<h1 id=\"見出し\">見出し</h1>\n"),
        "{html}"
    );
}

#[test]
fn a_long_preview_ends_at_a_line_with_a_note() {
    let report = converted(PREVIEW, &"値 a\n".repeat(200_000));
    let [Part::Note(note), Part::Markdown(text), _] = &report.parts[..] else {
        panic!("{report:?}");
    };
    assert!(note.text.starts_with("The preview shows only"));
    assert!(text.len() <= PREVIEW_LIMIT && text.ends_with("a\n"));
}

/// Deep structures must not end the process.
#[test]
fn deep_structures_have_a_result() {
    let sources = [
        "> ".repeat(5_000) + "a",
        "<div>".repeat(5_000),
        "[".repeat(5_000) + "a",
        "*a _b ".repeat(5_000),
        (0..200).map(|n| " ".repeat(n * 2) + "- a\n").collect(),
    ];
    for source in &sources {
        for to in [PREVIEW, PLAIN, CONTENTS] {
            converted(to, source);
        }
    }
    for source in &sources[..2] {
        let input = Input::new("").with("source", source.as_str());
        let problem = run(&Markdown, input.with_choice("to", HTML)).unwrap_err();
        assert!(problem.message.contains("more than 512 elements"));
    }
    for source in &sources[2..] {
        converted(HTML, source);
    }
    // Elements without an end tag are not inside each other.
    let source = format!("<ul>\n{}</ul>\n", "<li>a<br>\n".repeat(1_000));
    assert_eq!(html(&source).matches("</li>").count(), 1_000);
}

#[test]
fn the_start_page_recognizes_markdown() {
    let recognized = |text: &str| Markdown.recognize(Clip::Text(text)).is_some();
    assert!(recognized("# Title\n\n## Part\n\n- a\n"));
    assert!(recognized(
        "See [a](https://example.com).\n\n```sh\nls\n```\n"
    ));
    assert!(recognized("| a | b |\n|---|---|\n| 1 | 2 |\n\n- **x**\n"));
    for text in [
        "",
        "# comment\nkey = 1\n",
        "- a\n- b\n",
        "plain text",
        "fn main() { let a = b[0](1); }",
        "## comment\nkey: value\n",
    ] {
        assert!(!recognized(text), "{text}");
    }
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.MD");
    fs::write(&file, "text\n\n# Trail Notes\n").unwrap();
    let recognition = Markdown.recognize(Clip::Paths(std::slice::from_ref(&file)));
    let recognition = recognition.unwrap();
    assert_eq!(recognition.confidence, Confidence::Likely);
    assert_eq!(recognition.description, "Markdown, Trail Notes");
    run(&Markdown, recognition.input).unwrap();
    fs::write(&file, "\u{feff}# Trail Notes\n").unwrap();
    let recognition = Markdown.recognize(Clip::Paths(std::slice::from_ref(&file)));
    assert_eq!(recognition.unwrap().description, "Markdown, Trail Notes");
    assert_eq!(file_title(Start::CloudOnly), None);
    let missing = folder.path().join("b.md");
    assert!(Markdown.recognize(Clip::Paths(&[missing])).is_none());
}
