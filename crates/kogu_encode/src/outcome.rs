//! The parts of a result that several tools share.

use kogu_tool::{Bytes, Download, Language, Picture, Report, Text, Tone, format};

use crate::kind;

/// The longest text or file that a tool reads, in bytes. The tools keep the source and the
/// result in the memory.
pub const SOURCE_LIMIT: u64 = 100_000_000;
/// The longest text in the window, in bytes.
const TEXT_LIMIT: usize = 20_000_000;
/// The number of bytes that the window shows. The file contains all of them.
const BYTES_SHOWN: usize = 65_536;

/// Adds a text. The window shows only the start of a very long text, so the function
/// also adds a file with the complete text.
pub fn push_text(
    report: &mut Report,
    title: &str,
    mut content: String,
    language: Language,
    file_name: &'static str,
) {
    if content.len() <= TEXT_LIMIT {
        report.push(Text::new(title, content, language, file_name));
        return;
    }
    let complete = Download {
        file_name: format!("{file_name}.{}", language.extension()),
        content: content.as_bytes().into(),
        detail: format!("{title}, {}", format::bytes(content.len() as u64)),
    };
    content.truncate(content.floor_char_boundary(TEXT_LIMIT));
    let text = format!(
        "The window shows only the first {}. The file contains the complete text.",
        format::bytes(content.len() as u64)
    );
    *report = std::mem::take(report).note(Tone::Caution, text);
    report.push(Text::new(title, content, language, file_name));
    report.push(complete);
}

/// Adds bytes as a text or as an image, as numbers, and as a file.
///
/// The name of the file is `name`. Without an extension, the name gets the one of the
/// type.
pub fn push_bytes(report: &mut Report, title: &str, name: &str, bytes: &[u8]) {
    let kind = kind::of(bytes);
    let file_name = if name.contains('.') {
        name.to_owned()
    } else {
        format!("{name}.{}", kind.extension)
    };
    if kind.is_picture {
        report.push(Picture {
            title: title.to_owned(),
            content: bytes.into(),
            file_name: file_name.clone(),
        });
    }
    if let Some(text) = kind::readable(bytes) {
        let language = match kind.extension {
            "json" => Language::Json,
            "html" => Language::Html,
            "svg" | "xml" => Language::Xml,
            _ => Language::Plain,
        };
        push_text(report, title, text.to_owned(), language, "text");
    }
    push_numbers(report, bytes);
    report.push(Download {
        file_name,
        content: bytes.into(),
        detail: format!("{}, {}", kind.name, format::bytes(bytes.len() as u64)),
    });
}

/// Adds the first bytes as numbers.
pub fn push_numbers(report: &mut Report, bytes: &[u8]) {
    let shown = &bytes[..bytes.len().min(BYTES_SHOWN)];
    let title = if shown.len() < bytes.len() {
        format!("Bytes (the first {})", format::number(shown.len() as u64))
    } else {
        "Bytes".to_owned()
    };
    report.push(Bytes {
        title,
        content: shown.into(),
        start: 0,
    });
}

#[cfg(test)]
mod tests {
    use kogu_tool::Part;

    use super::*;

    #[test]
    fn a_long_text_is_complete_in_its_file() {
        let mut report = Report::new();
        push_text(
            &mut report,
            "A",
            "値".repeat(TEXT_LIMIT / 3 + 1),
            Language::Plain,
            "a",
        );
        let [Part::Note(note), Part::Text(text), Part::Download(file)] = &report.parts[..] else {
            panic!("{report:?}");
        };
        assert_eq!(note.tone, Tone::Caution);
        assert_eq!(text.content.len(), TEXT_LIMIT / 3 * 3);
        assert_eq!(file.content.len(), text.content.len() + 3);
        assert_eq!(file.file_name, "a.txt");
    }

    #[test]
    fn long_bytes_have_a_title_with_their_number() {
        let mut report = Report::new();
        push_bytes(&mut report, "Content", "decoded", &vec![0; BYTES_SHOWN + 1]);
        let [Part::Bytes(bytes), Part::Download(file)] = &report.parts[..] else {
            panic!("{report:?}");
        };
        assert_eq!(bytes.title, "Bytes (the first 65,536)");
        assert_eq!(bytes.content.len(), BYTES_SHOWN);
        assert_eq!(file.file_name, "decoded.bin");
        assert_eq!(file.detail, "Binary data, 65.5 KB");
    }
}
