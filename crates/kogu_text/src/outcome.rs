//! The parts of a result that several tools share.

use kogu_tool::{Download, Input, Language, Problem, Report, Text, Tone, format};

/// The longest text or file that a tool reads, in bytes. The tools keep the source and the
/// result in the memory.
pub const SOURCE_LIMIT: u64 = 20_000_000;
/// The longest text in the window, in bytes.
const TEXT_LIMIT: usize = 20_000_000;
/// The largest number of rows in a table or in a comparison.
pub const ROWS_LIMIT: usize = 100_000;
/// The mark that some editors write at the start of a file.
pub const BYTE_ORDER_MARK: char = '\u{feff}';

/// Returns the text of a field, or of the file in the field.
///
/// # Errors
///
/// Returns a problem if the text is longer than [`SOURCE_LIMIT`], or if the file is not
/// readable.
pub fn read(input: &Input, id: &'static str) -> Result<String, Problem> {
    let content = input.content(id);
    let text = content
        .text(SOURCE_LIMIT)
        .map_err(|problem| problem.in_field(id))?;
    if text.len() as u64 > SOURCE_LIMIT {
        let limit = format::bytes(SOURCE_LIMIT);
        return Err(Problem::new(format!("The text is longer than {limit}."))
            .hint("Divide the text into smaller parts.")
            .in_field(id));
    }
    Ok(text.into_owned())
}

/// Returns a text without the byte order mark at its start, and whether it had the mark.
pub fn split_mark(text: &str) -> (&str, bool) {
    match text.strip_prefix(BYTE_ORDER_MARK) {
        Some(rest) => (rest, true),
        None => (text, false),
    }
}

/// Adds a sentence if the source had a byte order mark, because the result has no mark.
pub fn note_mark(report: Report, has_mark: bool) -> Report {
    if has_mark {
        let text = "The text starts with a byte order mark. The result does not contain the mark.";
        report.note(Tone::Plain, text)
    } else {
        report
    }
}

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

/// Returns the names as a list in a sentence, such as `a, b, and c`.
pub fn sentence_list<S: AsRef<str>>(names: &[S]) -> String {
    match names {
        [] => String::new(),
        [name] => name.as_ref().to_owned(),
        [first, second] => format!("{} and {}", first.as_ref(), second.as_ref()),
        [names @ .., last] => {
            let names: Vec<_> = names.iter().map(AsRef::as_ref).collect();
            format!("{}, and {}", names.join(", "), last.as_ref())
        }
    }
}

#[cfg(test)]
mod tests {
    use kogu_tool::Part;

    use super::*;

    #[test]
    fn a_long_text_is_complete_in_its_file() {
        let mut report = Report::new();
        let text = "値".repeat(TEXT_LIMIT / 3 + 1);
        push_text(&mut report, "A", text, Language::Plain, "a");
        let [Part::Note(note), Part::Text(text), Part::Download(file)] = &report.parts[..] else {
            panic!("{report:?}");
        };
        assert_eq!(note.tone, Tone::Caution);
        assert_eq!(text.content.len(), TEXT_LIMIT / 3 * 3);
        assert_eq!(file.content.len(), text.content.len() + 3);
        assert_eq!(file.file_name, "a.txt");
    }

    #[test]
    fn a_text_over_the_limit_is_a_problem_of_its_field() {
        let length = usize::try_from(SOURCE_LIMIT).unwrap();
        let input = Input::new("").with("source", "a".repeat(length));
        assert_eq!(read(&input, "source").unwrap().len(), length);
        let input = Input::new("").with("source", "a".repeat(length + 1));
        let problem = read(&input, "source").unwrap_err();
        assert_eq!(problem.message, "The text is longer than 20.0 MB.");
        assert_eq!(problem.field, Some("source"));
    }

    #[test]
    fn a_list_of_names_is_a_part_of_a_sentence() {
        assert_eq!(sentence_list::<&str>(&[]), "");
        assert_eq!(sentence_list(&["a"]), "a");
        assert_eq!(sentence_list(&["a", "b"]), "a and b");
        assert_eq!(sentence_list(&["a", "b", "c"]), "a, b, and c");
    }
}
