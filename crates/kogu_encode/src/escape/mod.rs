//! The tool that escapes text for programs, documents, and shells.

mod code;
mod markup;
mod quoted;

use kogu_tool::{
    Choice, Clip, Confidence, Control, Field, Group, Info, Input, Language, Problem, Recognition,
    Report, Tone, Tool, format,
};

use crate::outcome;
use code::Dialect;
use markup::Unescaped;

static INFO: Info = Info {
    id: "escape",
    name: "Escape",
    summary: "Escape and unescape text for JSON, HTML, a shell, and other formats",
    group: Group::Encode,
    keywords: &[
        "unescape", "quote", "entity", "json", "html", "xml", "csv", "shell", "sql", "regex",
        "string",
    ],
    icon: "quote",
    contacts: None,
};

const ESCAPE: &str = "escape";
const UNESCAPE: &str = "unescape";
const MODES: &[Choice] = &[
    Choice::new(ESCAPE, "Escape"),
    Choice::new(UNESCAPE, "Unescape"),
];

const FORMATS: &[Choice] = &[
    Choice::new("json", "JSON"),
    Choice::new("javascript", "JavaScript"),
    Choice::new("html", "HTML"),
    Choice::new("xml", "XML"),
    Choice::new("csv", "CSV"),
    Choice::new("shell", "Shell"),
    Choice::new("powershell", "PowerShell"),
    Choice::new("sql", "SQL"),
    Choice::new("pattern", "Regular expression"),
    Choice::new("java", "Java"),
    Choice::new("c", "C"),
];

/// The part of a long text that the start page examines, in bytes.
const RECOGNIZED_START: usize = 65_536;
/// The fewest character references in a text that the start page recognizes.
const RECOGNIZED_REFERENCES: usize = 2;
/// The references that a program writes for the characters with a meaning in HTML.
const REFERENCES: [&str; 5] = ["&lt;", "&gt;", "&amp;", "&quot;", "&#"];

/// Escapes text for programs, documents, and shells.
#[derive(Debug)]
pub struct Escape;

impl Tool for Escape {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn modes(&self) -> &'static [Choice] {
        MODES
    }

    fn fields(&self, input: &Input) -> Vec<Field> {
        let is_escape = input.mode() != UNESCAPE;
        let source = if is_escape {
            Field::text("source", "Text", Language::Plain).hint("Type the text to escape")
        } else {
            Field::text("source", "Escaped text", Language::Plain)
                .hint("Paste the text with or without its quotation marks")
        };
        let mut fields = vec![source, Field::choice("format", "Format", FORMATS)];
        if !is_escape {
            return fields;
        }
        // The input is empty before the window adds the defaults.
        let format = match input.choice("format") {
            "" => "json",
            format => format,
        };
        if matches!(
            format,
            "json" | "javascript" | "shell" | "sql" | "java" | "c"
        ) {
            fields.push(Field::switch("has_quotes", "Quotation marks", true));
        }
        if matches!(format, "json" | "javascript" | "java" | "html") {
            fields.push(Field::switch("is_ascii", "Only ASCII", false));
        }
        fields
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        control.check()?;
        let source = input.text("source");
        let format = input.choice("format");
        if input.mode() == UNESCAPE {
            let mut report = Report::new();
            let text = if format == "html" {
                let Unescaped { text, replaced } = markup::unescape_html(source);
                if replaced > 0 {
                    let references = format::count(replaced, "reference");
                    let text = format!(
                        "The text contains {references} to numbers without a character. The result contains the character U+FFFD in their place."
                    );
                    report = report.note(Tone::Caution, text);
                }
                text
            } else {
                unescape(source, format)?
            };
            outcome::push_text(&mut report, "Text", text, Language::Plain, "unescaped");
            return Ok(report);
        }
        let has_quotes = input.is_on("has_quotes");
        let escaped = escape(source, format, has_quotes, input.is_on("is_ascii"))?;
        let mut report = Report::new();
        if format == "sql" && source.contains('\\') {
            report = report.note(
                Tone::Caution,
                "MySQL and MariaDB read a backslash as an escape. Double each backslash for them.",
            );
        }
        let language = match format {
            "json" => Language::Json,
            "javascript" => Language::JavaScript,
            "html" => Language::Html,
            "xml" => Language::Xml,
            "shell" => Language::Shell,
            "sql" => Language::Sql,
            "java" => Language::Java,
            _ => Language::Plain,
        };
        outcome::push_text(&mut report, "Escaped text", escaped, language, "escaped");
        Ok(report)
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Text(text) = clip else {
            return None;
        };
        let (format, description) = recognize(text)?;
        let input = Input::new(UNESCAPE)
            .with("source", text)
            .with_choice("format", format);
        Some(Recognition::new(Confidence::Likely, description, input))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        let source = if mode == UNESCAPE {
            r#""Kogu says \"hello\".\n\u3053\u3093\u306b\u3061\u306f""#
        } else {
            "Path:\tC:\\tools\nShe said \"it's ready\"."
        };
        Some(Input::new(mode).with("source", source))
    }
}

fn escape(text: &str, format: &str, has_quotes: bool, is_ascii: bool) -> Result<String, Problem> {
    let code = |dialect, is_ascii| {
        let escaped = code::escape(text, dialect, is_ascii);
        if has_quotes {
            format!("\"{escaped}\"")
        } else {
            escaped
        }
    };
    Ok(match format {
        "javascript" => code(Dialect::JavaScript, is_ascii),
        "java" => code(Dialect::Java, is_ascii),
        // The window has no switch for C, so a value from another format has no effect.
        "c" => code(Dialect::C, false),
        "html" => markup::escape_html(text, is_ascii),
        "xml" => markup::escape_xml(text)?,
        "csv" => quoted::escape_cell(text),
        "shell" => quoted::escape_shell(text, has_quotes)?,
        "powershell" => quoted::escape_powershell(text),
        "sql" => quoted::escape_sql(text, has_quotes),
        "pattern" => code::escape_pattern(text),
        _ => code(Dialect::Json, is_ascii),
    })
}

/// Removes the escapes of all formats except HTML.
fn unescape(text: &str, format: &str) -> Result<String, Problem> {
    match format {
        "javascript" => code::unescape(text, Dialect::JavaScript),
        "java" => code::unescape(text, Dialect::Java),
        "c" => code::unescape(text, Dialect::C),
        "xml" => markup::unescape_xml(text),
        "csv" => quoted::unescape_cell(text),
        "shell" => quoted::unescape_shell(text),
        "powershell" => quoted::unescape_powershell(text),
        "sql" => quoted::unescape_sql(text),
        "pattern" => code::unescape_pattern(text),
        _ => code::unescape(text, Dialect::Json),
    }
}

/// Returns the format and a description of an escaped text.
fn recognize(text: &str) -> Option<(&'static str, &'static str)> {
    let start = &text[..text.floor_char_boundary(RECOGNIZED_START)];
    if text.len() > 2 && text.starts_with('"') && text.ends_with('"') {
        let is_escaped = ["\\n", "\\\"", "\\u"]
            .iter()
            .any(|escape| start.contains(escape));
        // The function reads only a short text completely.
        let is_part = start.len() < text.len();
        let is_json = is_escaped && (is_part || code::unescape(text, Dialect::Json).is_ok());
        return is_json.then_some(("json", "Escaped JSON text"));
    }
    // A document in HTML contains the same references, but it starts with an element.
    if text.starts_with('<') {
        return None;
    }
    let references = REFERENCES.iter().map(|name| start.matches(name).count());
    let is_html = references.sum::<usize>() >= RECOGNIZED_REFERENCES;
    is_html.then_some(("html", "Text with HTML character references"))
}

#[cfg(test)]
mod tests {
    use kogu_tool::{Part, testing};

    use super::*;

    fn escape(format: &'static str, input: Input) -> Report {
        testing::run(&Escape, input.with_choice("format", format)).unwrap()
    }

    #[test]
    fn the_first_result_is_a_json_text() {
        let input = Input::new("escape").with("source", "a\n\"値\"");
        let report = testing::run(&Escape, input).unwrap();
        assert_eq!(report.first_text(), "\"a\\n\\\"値\\\"\"");
    }

    #[test]
    fn each_format_has_its_result() {
        let source = "it's <a> \"b\" $x.\\\n";
        let expected = [
            ("json", r#""it's <a> \"b\" $x.\\\n""#),
            ("javascript", r#""it's <a> \"b\" $x.\\\n""#),
            ("html", "it&#39;s &lt;a&gt; &quot;b&quot; $x.\\\n"),
            ("xml", "it&apos;s &lt;a&gt; &quot;b&quot; $x.\\\n"),
            ("csv", "\"it's <a> \"\"b\"\" $x.\\\n\""),
            ("shell", "'it'\\''s <a> \"b\" $x.\\\n'"),
            ("powershell", "'it''s <a> \"b\" $x.\\\n'"),
            ("sql", "'it''s <a> \"b\" $x.\\\n'"),
            ("pattern", r#"it's <a> "b" \$x\.\\\n"#),
            ("java", r#""it's <a> \"b\" $x.\\\n""#),
            ("c", r#""it's <a> \"b\" $x.\\\n""#),
        ];
        assert_eq!(expected.len(), FORMATS.len());
        for (format, expected) in expected {
            let report = escape(format, Input::new("escape").with("source", source));
            assert_eq!(report.first_text(), expected, "{format}");
            let input = Input::new("unescape").with("source", expected);
            let report = escape(format, input);
            assert_eq!(report.first_text(), source, "{format}");
        }
    }

    #[test]
    fn a_note_counts_the_numbers_without_a_character() {
        let input = Input::new("unescape").with("source", "&lt;&#0;&#xD800;");
        let report = escape("html", input);
        assert_eq!(report.first_text(), "<\u{fffd}\u{fffd}");
        let Some(Part::Note(note)) = report.parts.first() else {
            panic!("{report:?}");
        };
        assert_eq!(note.tone, Tone::Caution);
        assert_eq!(
            note.text,
            "The text contains 2 references to numbers without a character. The result contains the character U+FFFD in their place."
        );
        let input = Input::new("unescape").with("source", "&lt;");
        assert_eq!(escape("html", input).parts.len(), 1);
        // XML permits no such number.
        let input = Input::new("unescape")
            .with("source", "&#0;")
            .with_choice("format", "xml");
        assert!(testing::run(&Escape, input).is_err());
    }

    #[test]
    fn only_useful_fields_appear() {
        let fields = |mode, format| {
            let input = Input::new(mode).with_choice("format", format);
            let fields = Escape.fields(&testing::complete(&Escape, input));
            fields
                .iter()
                .skip(2)
                .map(|field| field.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(fields("escape", "json"), ["has_quotes", "is_ascii"]);
        assert_eq!(fields("escape", "html"), ["is_ascii"]);
        assert_eq!(fields("escape", "sql"), ["has_quotes"]);
        assert!(fields("escape", "csv").is_empty());
        assert!(fields("unescape", "json").is_empty());
    }

    #[test]
    fn a_hidden_switch_has_no_effect() {
        let input = Input::new("escape")
            .with("source", "é")
            .with("is_ascii", true);
        assert_eq!(escape("c", input).first_text(), "\"é\"");
        let input = Input::new("escape")
            .with("source", "é")
            .with("is_ascii", true);
        assert_eq!(escape("json", input).first_text(), "\"\\u00e9\"");
    }

    #[test]
    fn the_start_page_knows_escaped_texts() {
        let recognized = |text: &str| {
            let found = Escape.recognize(Clip::Text(text))?;
            assert_eq!(found.input.mode(), "unescape");
            Some((found.confidence, found.input.choice("format")))
        };
        let json = Some((Confidence::Likely, "json"));
        assert_eq!(recognized(r#""a\nb""#), json);
        assert_eq!(recognized(r#""\u3042""#), json);
        assert_eq!(recognized(&format!("\"{}\"", "a\\n".repeat(100_000))), json);
        let html = Some((Confidence::Likely, "html"));
        assert_eq!(recognized("&lt;p&gt;"), html);
        for text in [
            "\"a\"",
            "\"a\\nb",
            "a\\nb",
            "\"a\", \"\\n\"",
            "a &amp; b",
            "<p>&lt;&gt;</p>",
        ] {
            assert_eq!(recognized(text), None, "{text}");
        }
    }
}
