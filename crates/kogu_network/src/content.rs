//! The display of a received body.

use kogu_tool::{
    Bytes, Cell, Column, Download, Language, Picture, Report, Table, Text, Tone, format,
};
use serde::de::IgnoredAny;

use crate::json;

/// The longest text in the window, in bytes.
const TEXT_LIMIT: usize = 20_000_000;
/// The number of bytes that the window shows. The file contains all of them.
const BYTES_SHOWN: usize = 65_536;

/// The signature of a file, its position, the extension, and whether the window can show
/// the file as an image.
const SIGNATURES: &[(usize, &[u8], &str, bool)] = &[
    (0, b"\x89PNG\r\n\x1a\n", "png", true),
    (0, b"\xff\xd8\xff", "jpg", true),
    (0, b"GIF87a", "gif", true),
    (0, b"GIF89a", "gif", true),
    (8, b"WEBP", "webp", true),
    (0, b"II*\0", "tiff", true),
    (0, b"MM\0*", "tiff", true),
    (0, b"%PDF-", "pdf", false),
    (0, b"\x1f\x8b\x08", "gz", false),
    (0, b"PK\x03\x04", "zip", false),
    (0, b"wOF2", "woff2", false),
    (4, b"ftyp", "mp4", false),
];

/// The end of a media type, and the language of the text.
const LANGUAGES: &[(&str, Language)] = &[
    ("ndjson", Language::JsonLines),
    ("jsonl", Language::JsonLines),
    ("json", Language::Json),
    ("html", Language::Html),
    ("xml", Language::Xml),
    ("css", Language::Css),
    ("javascript", Language::JavaScript),
    ("csv", Language::Csv),
    ("yaml", Language::Yaml),
    ("markdown", Language::Markdown),
];

/// Adds a body as an image, as a text, or as bytes.
///
/// `media_type` is the value of the header `Content-Type`. The name of a saved file is
/// `name` with the extension of the content.
pub fn push(
    report: &mut Report,
    title: &str,
    name: &'static str,
    content: &[u8],
    media_type: &str,
) {
    let text = match from_signature(content) {
        Some(_) => None,
        None => read(content, media_type),
    };
    let Some(text) = text else {
        push_bytes(report, title, name, content);
        return;
    };
    let language = language(&text, media_type);
    if language == Language::Xml && is_svg(&text) {
        report.push(Picture {
            title: format!("{title} as an image"),
            content: content.into(),
            file_name: format!("{name}.svg"),
        });
    }
    let laid_out = (language == Language::Json)
        .then(|| json::pretty(&text, TEXT_LIMIT))
        .flatten();
    if let Some(text) = laid_out {
        report.push(Text::new(title, text, language, name));
        return;
    }
    if text.len() <= TEXT_LIMIT {
        report.push(Text::new(title, text, language, name));
        return;
    }
    let shown = &text[..text.floor_char_boundary(TEXT_LIMIT)];
    let note = format!(
        "The window shows only the first {}. The file contains the complete text.",
        format::bytes(shown.len() as u64)
    );
    *report = std::mem::take(report).note(Tone::Caution, note);
    report.push(Text::new(title, shown, language, name));
    report.push(download(
        format!("{name}.{}", language.extension()),
        content,
    ));
}

/// Adds binary data as an image or as bytes, and as a file.
fn push_bytes(report: &mut Report, title: &str, name: &str, content: &[u8]) {
    let (extension, is_picture) = from_signature(content).unwrap_or(("bin", false));
    let file_name = format!("{name}.{extension}");
    if is_picture {
        report.push(Picture {
            title: title.to_owned(),
            content: content.into(),
            file_name: file_name.clone(),
        });
    } else {
        push_numbers(report, title, content);
    }
    report.push(download(file_name, content));
}

fn from_signature(content: &[u8]) -> Option<(&'static str, bool)> {
    let found = SIGNATURES.iter().find(|(start, signature, ..)| {
        let has_container = *signature != b"WEBP" || content.starts_with(b"RIFF");
        has_container
            && content
                .get(*start..)
                .is_some_and(|rest| rest.starts_with(signature))
    });
    found.map(|(_, _, extension, is_picture)| (*extension, *is_picture))
}

fn push_numbers(report: &mut Report, title: &str, content: &[u8]) {
    let shown = &content[..content.len().min(BYTES_SHOWN)];
    let title = if shown.len() < content.len() {
        format!(
            "{title} (the first {} bytes)",
            format::number(shown.len() as u64)
        )
    } else {
        title.to_owned()
    };
    report.push(Bytes {
        title,
        content: shown.into(),
        start: 0,
    });
}

fn download(file_name: String, content: &[u8]) -> Download {
    Download {
        file_name,
        content: content.into(),
        detail: format::bytes(content.len() as u64),
    }
}

/// Returns a table with names and values, such as headers.
pub fn pairs(title: impl Into<String>, pairs: impl Iterator<Item = (String, String)>) -> Table {
    Table {
        title: title.into(),
        columns: vec![Column::code("Name"), Column::code("Value")],
        rows: pairs
            .map(|(name, value)| vec![Cell::from(name), Cell::from(value)])
            .collect(),
    }
}

/// Returns the text of a body, or `None` for binary data. The byte order mark and then the
/// header name the encoding. Without both, the text is UTF-8.
pub fn read(content: &[u8], media_type: &str) -> Option<String> {
    let named = parameter(media_type, "charset")
        .and_then(|name| encoding_rs::Encoding::for_label(name.as_bytes()));
    let encoding = encoding_rs::Encoding::for_bom(content).map(|(encoding, _)| encoding);
    let text = match encoding.or(named) {
        Some(encoding) => {
            let (text, _, has_errors) = encoding.decode(content);
            if has_errors {
                return None;
            }
            text.into_owned()
        }
        None => std::str::from_utf8(content).ok()?.to_owned(),
    };
    let is_control = |byte: u8| matches!(byte, 0..=8 | 11 | 14..=26 | 28..=31 | 127);
    (!text.bytes().any(is_control)).then_some(text)
}

/// Returns a parameter of a header value, such as `charset` in `text/html; charset=utf-8`.
fn parameter<'a>(value: &'a str, name: &str) -> Option<&'a str> {
    value.split(';').skip(1).find_map(|part| {
        let (found, value) = part.split_once('=')?;
        let is_same = found.trim().eq_ignore_ascii_case(name);
        is_same.then(|| value.trim().trim_matches('"'))
    })
}

fn language(text: &str, media_type: &str) -> Language {
    let essence = media_type.split(';').next().unwrap_or_default();
    let essence = essence.trim().to_ascii_lowercase();
    let named = LANGUAGES
        .iter()
        .find(|(ending, _)| essence.ends_with(ending))
        .map(|(_, language)| *language);
    if let Some(language) = named {
        return language;
    }
    let text = text.trim_start();
    let start = text[..text.floor_char_boundary(64)].to_ascii_lowercase();
    // A line of a log also starts with a bracket, so only a complete value is JSON.
    let is_json = start.starts_with(['{', '[']) && serde_json::from_str::<IgnoredAny>(text).is_ok();
    if is_json {
        Language::Json
    } else if start.starts_with("<!doctype html") || start.starts_with("<html") {
        Language::Html
    } else if start.starts_with("<?xml") || start.starts_with("<svg") || essence.contains("svg") {
        Language::Xml
    } else {
        Language::Plain
    }
}

/// Returns whether an XML text is an image. Only the start of the text decides.
fn is_svg(text: &str) -> bool {
    const START: usize = 1024;
    text[..text.floor_char_boundary(START)].contains("<svg")
}

#[cfg(test)]
mod tests {
    use kogu_tool::Part;

    use super::*;

    fn shown(content: &[u8], media_type: &str) -> Vec<Part> {
        let mut report = Report::new();
        push(&mut report, "Body", "response", content, media_type);
        report.parts
    }

    #[test]
    fn a_json_body_has_a_layout() {
        for media_type in ["application/json", "application/problem+json; a=b", ""] {
            let parts = shown(b"{\"a\":1}", media_type);
            let [Part::Text(text)] = &parts[..] else {
                panic!("{parts:?}");
            };
            assert_eq!(text.content, "{\n  \"a\": 1\n}");
            assert_eq!(text.language, Language::Json);
        }
        let parts = shown(b"{a", "application/json");
        assert!(matches!(&parts[..], [Part::Text(text)] if text.content == "{a"));
    }

    #[test]
    fn the_header_names_the_encoding() {
        // The bytes are the output of `printf '値' | iconv -t SHIFT_JIS`.
        let content = b"\x92\x6c";
        assert_eq!(
            read(content, "text/plain; charset=\"Shift_JIS\"").unwrap(),
            "値"
        );
        assert_eq!(read(content, "text/plain"), None);
        assert_eq!(read(b"\xef\xbb\xbfa", "").unwrap(), "a");
        assert_eq!(read(b"\xff\xfea\0", "").unwrap(), "a");
        assert_eq!(read(b"a\0", ""), None);
        assert_eq!(read(b"", "").unwrap(), "");
    }

    #[test]
    fn images_and_other_bytes_have_a_file() {
        let parts = shown(b"\x89PNG\r\n\x1a\n....", "text/plain");
        let [Part::Picture(picture), Part::Download(file)] = &parts[..] else {
            panic!("{parts:?}");
        };
        assert_eq!(picture.file_name, "response.png");
        assert_eq!(file.content.len(), 12);

        let parts = shown(&vec![0; BYTES_SHOWN + 1], "application/octet-stream");
        let [Part::Bytes(bytes), Part::Download(file)] = &parts[..] else {
            panic!("{parts:?}");
        };
        assert_eq!(bytes.title, "Body (the first 65,536 bytes)");
        assert_eq!(file.file_name, "response.bin");

        let parts = shown(
            b"<svg xmlns='http://www.w3.org/2000/svg'/>",
            "image/svg+xml",
        );
        assert!(matches!(&parts[..], [Part::Picture(_), Part::Text(_)]));
    }

    #[test]
    fn a_long_text_is_complete_in_its_file() {
        let text = "値".repeat(TEXT_LIMIT / 3 + 1);
        let parts = shown(text.as_bytes(), "text/html");
        let [Part::Note(note), Part::Text(shown), Part::Download(file)] = &parts[..] else {
            panic!("{parts:?}");
        };
        assert_eq!(note.tone, Tone::Caution);
        assert!(shown.content.len() <= TEXT_LIMIT);
        assert_eq!(file.content.len(), text.len());
        assert_eq!(file.file_name, "response.html");
    }
}
