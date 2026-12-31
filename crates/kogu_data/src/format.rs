//! The formats, and how the tool finds the format of a text.

use std::path::Path;

use kogu_tool::{Choice, Control, Language};

use crate::json;

/// A format for structured data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// JSON, with or without comments.
    Json,
    /// YAML with one or more documents.
    Yaml,
    /// XML.
    Xml,
    /// TOML.
    Toml,
}

/// The choice that finds the format in the text.
pub const DETECT: &str = "detect";

/// The formats in the window, with the choice for an unknown one.
pub const FORMATS: &[Choice] = &[
    Choice::new(DETECT, "Detect"),
    Choice::new("json", "JSON"),
    Choice::new("yaml", "YAML"),
    Choice::new("xml", "XML"),
    Choice::new("toml", "TOML"),
];

/// The formats of a result.
pub const TARGETS: &[Choice] = &[
    Choice::new("json", "JSON"),
    Choice::new("yaml", "YAML"),
    Choice::new("xml", "XML"),
    Choice::new("toml", "TOML"),
];

impl Format {
    /// Returns the format of a choice. The choice [`DETECT`] has none.
    pub fn from_choice(id: &str) -> Option<Self> {
        match id {
            "json" => Some(Self::Json),
            "yaml" => Some(Self::Yaml),
            "xml" => Some(Self::Xml),
            "toml" => Some(Self::Toml),
            _ => None,
        }
    }

    /// Returns the identifier of the choice.
    pub const fn choice(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::Yaml => "yaml",
            Self::Xml => "xml",
            Self::Toml => "toml",
        }
    }

    /// Returns the format that belongs to the extension of a file.
    pub fn from_path(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        Some(match extension.as_str() {
            "json" | "jsonc" | "geojson" | "webmanifest" | "ipynb" | "har" => Self::Json,
            "yaml" | "yml" => Self::Yaml,
            "xml" | "xsd" | "xsl" | "xslt" | "svg" | "rss" | "atom" | "plist" | "pom" | "wsdl"
            | "csproj" | "storyboard" | "xib" => Self::Xml,
            "toml" => Self::Toml,
            _ => return None,
        })
    }

    /// Returns the name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Json => "JSON",
            Self::Yaml => "YAML",
            Self::Xml => "XML",
            Self::Toml => "TOML",
        }
    }

    /// Returns the language for the colors.
    pub const fn language(self) -> Language {
        match self {
            Self::Json => Language::Json,
            Self::Yaml => Language::Yaml,
            Self::Xml => Language::Xml,
            Self::Toml => Language::Toml,
        }
    }
}

/// Returns the format of a text. A wrong text has the format that its first signs show, so
/// the problem of the reader explains the error in the terms of the format. `None` means
/// that the text has no sign of a format.
pub fn detect(source: &str) -> Option<Format> {
    let text = source.trim_start_matches('\u{feff}').trim_start();
    let first = text.chars().next()?;
    match first {
        '<' => Some(Format::Xml),
        '{' if starts_with_text(&text[1..]) => Some(Format::Json),
        '/' if text.starts_with("//") || text.starts_with("/*") => Some(Format::Json),
        '[' if is_header(text) && !is_json(source) => Some(Format::Toml),
        '[' if starts_with_plain_word(&text[1..]) && !is_json(source) => Some(Format::Yaml),
        '[' => Some(Format::Json),
        '{' => Some(Format::Yaml),
        _ if is_json(source) => Some(Format::Json),
        _ => text.lines().find_map(line_format),
    }
}

/// Returns whether an object starts as in JSON, and not as in the braces of YAML.
fn starts_with_text(rest: &str) -> bool {
    let rest = rest.trim_start();
    rest.is_empty() || rest.starts_with(['"', '}', '/', ','])
}

fn starts_with_plain_word(rest: &str) -> bool {
    let rest = rest.trim_start();
    let word: String = rest.chars().take_while(|c| c.is_alphabetic()).collect();
    !word.is_empty() && !matches!(word.as_str(), "true" | "false" | "null")
}

fn is_json(source: &str) -> bool {
    json::read(source, &Control::default()).is_ok()
}

/// Returns whether the first line is a header of TOML, such as `[package]`.
fn is_header(text: &str) -> bool {
    let line = text.lines().next().unwrap_or_default();
    let line = line.split('#').next().unwrap_or_default().trim_end();
    let name = line
        .strip_prefix("[[")
        .and_then(|line| line.strip_suffix("]]"))
        .or_else(|| {
            line.strip_prefix('[')
                .and_then(|line| line.strip_suffix(']'))
        });
    let is_name = |c: char| c.is_ascii_alphanumeric() || "_-. \"'".contains(c);
    name.is_some_and(|name| !name.trim().is_empty() && name.chars().all(is_name))
}

/// Returns the format that a line shows, or `None` for a comment and for an unknown line.
fn line_format(line: &str) -> Option<Format> {
    let line = line.trim();
    if line.starts_with("---") || line.starts_with("%YAML") || line.starts_with("- ") || line == "-"
    {
        return Some(Format::Yaml);
    }
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    if is_header(line) {
        return Some(Format::Toml);
    }
    let mut quote = None;
    let mut characters = line.chars().peekable();
    while let Some(character) = characters.next() {
        match (quote, character) {
            (Some(open), c) if open == c => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(character),
            (None, '=') => return Some(Format::Toml),
            (None, ':') if characters.peek().is_none_or(|next| next.is_whitespace()) => {
                return Some(Format::Yaml);
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_signs_show_the_format() {
        let cases = [
            ("{\"a\": 1", Some(Format::Json)),
            ("{", Some(Format::Json)),
            ("{}", Some(Format::Json)),
            ("[1, 2", Some(Format::Json)),
            ("[]", Some(Format::Json)),
            ("[1]", Some(Format::Json)),
            ("[\"a\"]", Some(Format::Json)),
            ("// a\n{}", Some(Format::Json)),
            ("12", Some(Format::Json)),
            ("\u{feff} \"a\"", Some(Format::Json)),
            ("{a: 1}", Some(Format::Yaml)),
            ("{'a': 1}", Some(Format::Yaml)),
            ("[a, b]", Some(Format::Yaml)),
            ("[a]", Some(Format::Toml)),
            ("[a.\"b c\"] # d\ne = 1", Some(Format::Toml)),
            ("[[a]]", Some(Format::Toml)),
            ("# c\n\na = \"b: c\"", Some(Format::Toml)),
            ("\"a:b\" = 1", Some(Format::Toml)),
            ("a: b = c", Some(Format::Yaml)),
            ("a:", Some(Format::Yaml)),
            ("- a", Some(Format::Yaml)),
            ("---\na", Some(Format::Yaml)),
            ("<a", Some(Format::Xml)),
            ("http://example.com", None),
            ("a b c", None),
            ("", None),
            ("値", None),
        ];
        for (source, expected) in cases {
            assert_eq!(detect(source), expected, "{source}");
        }
    }

    #[test]
    fn an_extension_shows_the_format() {
        let format = |name: &str| Format::from_path(Path::new(name));
        assert_eq!(format("a.JSON"), Some(Format::Json));
        assert_eq!(format("a.yml"), Some(Format::Yaml));
        assert_eq!(format("a.svg"), Some(Format::Xml));
        assert_eq!(format("Cargo.toml"), Some(Format::Toml));
        assert_eq!(format("json"), None);
    }

    #[test]
    fn each_target_has_a_format() {
        for choice in TARGETS {
            let format = Format::from_choice(choice.id).unwrap();
            assert_eq!((format.choice(), format.name()), (choice.id, choice.label));
        }
        assert_eq!(Format::from_choice(DETECT), None);
    }
}
