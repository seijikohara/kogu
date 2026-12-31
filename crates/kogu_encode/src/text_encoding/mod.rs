//! The tool that reads and writes text in other encodings than UTF-8.

mod charset;
mod mojibake;

use std::{fs, io::Read as _, path::Path, sync::Arc};

use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE};
use kogu_tool::{
    Cell, Choice, Clip, Column, Confidence, Content, Control, Download, Fact, Field, Group, Info,
    Input, Language, Part, Problem, Recognition, Report, Table, Tone, Tool, format,
};

use crate::{
    codec::{self, Alphabet},
    kind,
    outcome::{self, SOURCE_LIMIT},
};
use charset::POSITIONS_LIMIT;

static INFO: Info = Info {
    id: "text-encoding",
    name: "Text Encoding",
    summary: "Read and write text in Shift_JIS, UTF-16, and other encodings",
    group: Group::Encode,
    keywords: &[
        "charset",
        "character",
        "shift_jis",
        "sjis",
        "euc-jp",
        "utf-8",
        "utf-16",
        "latin1",
        "bom",
        "mojibake",
        "crlf",
        "line ends",
    ],
    icon: "languages",
    contacts: None,
};

const READ: &str = "read";
const WRITE: &str = "write";
const MODES: &[Choice] = &[Choice::new(READ, "Read"), Choice::new(WRITE, "Write")];

const DETECT: &str = "detect";
/// The choices of the mode `Read`: the detection and all encodings.
const SOURCE_CHARSETS: [Choice; charset::CHARSETS.len() + 1] = {
    let mut choices = [Choice::new(DETECT, "Detect"); charset::CHARSETS.len() + 1];
    let mut index = 0;
    while index < charset::CHARSETS.len() {
        choices[index + 1] = charset::CHARSETS[index];
        index += 1;
    }
    choices
};

const LINE_ENDS: &[Choice] = &[
    Choice::new("keep", "Keep"),
    Choice::new("lf", "LF"),
    Choice::new("crlf", "CRLF"),
    Choice::new("cr", "CR"),
];

/// The part of a file that the start page examines, in bytes.
const RECOGNIZED_START: usize = 65_536;
/// The longest character in an encoding of the tool, in bytes. The start of a file can
/// end inside a character.
const CHARACTER_LENGTH: usize = 4;

/// Reads and writes text in other encodings than UTF-8.
#[derive(Debug)]
pub struct TextEncoding;

impl Tool for TextEncoding {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn modes(&self) -> &'static [Choice] {
        MODES
    }

    fn fields(&self, input: &Input) -> Vec<Field> {
        if input.mode() != WRITE {
            return vec![
                Field::content("source", "Bytes", Language::Plain)
                    .hint("Drop a file, or paste hexadecimal text or Base64"),
                Field::choice("encoding", "Encoding", &SOURCE_CHARSETS),
            ];
        }
        let mut fields = vec![
            Field::text("source", "Text", Language::Plain).hint("Type the text to write"),
            Field::choice("encoding", "Encoding", charset::CHARSETS),
            Field::choice("line_ends", "Line ends", LINE_ENDS),
        ];
        let encoding = charset::from_id(input.choice("encoding")).unwrap_or(UTF_8);
        if mark(encoding).is_some() {
            fields.push(Field::switch("has_mark", "Byte order mark", false));
        }
        fields
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        if input.mode() == WRITE {
            write(input, control)
        } else {
            read(input, control)
        }
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Paths([path]) = clip else {
            return None;
        };
        let encoding = recognize(path)?;
        let input = Input::new(READ)
            .with("source", vec![path.clone()])
            .with_choice("encoding", DETECT);
        let description = format!("Text in {}", charset::name(encoding));
        Some(Recognition::new(Confidence::Likely, description, input))
    }

    /// A text from another tool has no bytes, so the function selects the mode `Write`.
    fn receive(&self, text: &Arc<str>) -> Option<Input> {
        Some(Input::new(WRITE).with("source", text))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        let input = Input::new(mode);
        Some(if mode == WRITE {
            input
                .with("source", "東京の天気は晴れです。\n")
                .with_choice("encoding", "shift_jis")
                .with_choice("line_ends", "crlf")
        } else {
            // The output of the codec `cp932` in Python for the text of the other mode.
            input.with(
                "source",
                "93 8c 8b 9e 82 cc 93 56 8b 43 82 cd 90 b0 82 ea 82 c5 82 b7 81 42 0d 0a",
            )
        })
    }
}

/// Returns the byte order mark of an encoding.
fn mark(encoding: &'static Encoding) -> Option<&'static [u8]> {
    if encoding == UTF_8 {
        Some(b"\xEF\xBB\xBF")
    } else if encoding == UTF_16LE {
        Some(b"\xFF\xFE")
    } else if encoding == UTF_16BE {
        Some(b"\xFE\xFF")
    } else {
        None
    }
}

fn read(input: &Input, control: &Control) -> Result<Report, Problem> {
    let source = input.content("source");
    let mut report = Report::new();
    let bytes = match source {
        Content::File(_) => source.bytes(SOURCE_LIMIT)?.into_owned(),
        Content::Text(text) if !text.is_ascii() => {
            report = report.note(
                Tone::Plain,
                "The source is a text, not bytes. The tool reads its bytes in UTF-8.",
            );
            text.as_bytes().to_vec()
        }
        Content::Text(text) => {
            let alphabet = codec::detect(text, &[Alphabet::Hex, Alphabet::Base64]);
            codec::decode(text, alphabet, control).map_err(|problem| {
                problem.hint("Paste hexadecimal text or Base64, or drop a file.")
            })?
        }
    };
    let selected = charset::from_id(input.choice("encoding"));
    let (encoding, reason) = match selected {
        Some(encoding) => (encoding, ""),
        None => charset::detect(&bytes, false),
    };
    let name = charset::name(encoding);
    let found = Encoding::for_bom(&bytes);
    let length = match found {
        Some((marked, length)) if marked == encoding => length,
        Some((marked, _)) => {
            let marked = charset::name(marked);
            report = report.note(
                Tone::Caution,
                format!("The source starts with the byte order mark of {marked}, not of {name}."),
            );
            0
        }
        None => 0,
    };
    let decoded = charset::decode(&bytes[length..], length, encoding, control)?;
    if decoded.error_count > 0 {
        let amount = format::count(decoded.error_count, "part");
        let verb = if decoded.error_count == 1 {
            "is"
        } else {
            "are"
        };
        report = report.note(
            Tone::Caution,
            format!("{amount} of the source {verb} not text in {name}."),
        );
    }
    let ends = LineEnds::count(&decoded.text);
    if ends.is_mixed() {
        report = report.note(Tone::Caution, "The text has different line ends.");
    }
    let original = mojibake::restore(&decoded.text, control)?;
    if let Some(original) = &original {
        let wrong = charset::name(original.wrong);
        let mut text = format!(
            "The text looks like UTF-8 that a program read as {wrong}. The original text is below."
        );
        if original.gaps > 0 {
            text.push_str(" The program lost the characters with the sign \u{fffd}.");
        }
        report = report.note(Tone::Caution, text);
    }
    let tone = if ends.is_mixed() {
        Tone::Caution
    } else {
        Tone::Plain
    };
    let has_mark = if found.is_some() { "Yes" } else { "No" };
    let characters = decoded.text.chars().count() as u64;
    let mut reason = reason.to_owned();
    if !reason.is_empty() {
        reason.insert_str(0, "detected ");
    }
    let facts = vec![
        Fact::new("Encoding", name).note(reason),
        Fact::new("Byte order mark", has_mark),
        Fact::new("Line ends", ends.to_string()).tone(tone),
        Fact::new("Characters", format::number(characters)),
        Fact::new("Size", format::bytes(bytes.len() as u64)),
    ];
    let title = "Text";
    outcome::push_text(&mut report, title, decoded.text, Language::Plain, "text");
    report = report.facts("Information", facts);
    if let Some(original) = original {
        let title = "Original text";
        outcome::push_text(
            &mut report,
            title,
            original.text,
            Language::Plain,
            "original",
        );
    }
    if !decoded.errors.is_empty() {
        let rows = decoded.errors.iter().map(|range| {
            let hex: Vec<_> = bytes[range.clone()]
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            vec![
                Cell::ordered(format::number(range.start as u64), range.start as f64),
                Cell::from(hex.join(" ")),
            ]
        });
        report.push(Table {
            title: limited_title("Bytes without a character", decoded.error_count),
            columns: vec![Column::number("Position"), Column::code("Bytes")],
            rows: rows.collect(),
        });
    }
    Ok(report)
}

/// Returns the title of a table that contains only the first positions.
fn limited_title(title: &str, count: usize) -> String {
    if count > POSITIONS_LIMIT {
        let limit = format::number(POSITIONS_LIMIT as u64);
        format!("{title} (the first {limit})")
    } else {
        title.to_owned()
    }
}

/// The number of the ends of lines in a text.
#[derive(Debug, Default, PartialEq, Eq)]
struct LineEnds {
    lf: usize,
    crlf: usize,
    cr: usize,
}

impl LineEnds {
    fn count(text: &str) -> Self {
        let bytes = text.as_bytes();
        let mut ends = Self::default();
        for (index, byte) in bytes.iter().enumerate() {
            match byte {
                b'\r' if bytes.get(index + 1) == Some(&b'\n') => ends.crlf += 1,
                b'\r' => ends.cr += 1,
                b'\n' if index > 0 && bytes[index - 1] == b'\r' => {}
                b'\n' => ends.lf += 1,
                _ => {}
            }
        }
        ends
    }

    fn all(&self) -> impl Iterator<Item = (&'static str, usize)> {
        let ends = [("CRLF", self.crlf), ("LF", self.lf), ("CR", self.cr)];
        ends.into_iter().filter(|(_, count)| *count > 0)
    }

    fn is_mixed(&self) -> bool {
        self.all().count() > 1
    }
}

impl std::fmt::Display for LineEnds {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let ends: Vec<_> = self.all().collect();
        match ends.as_slice() {
            [] => formatter.write_str("None"),
            [(name, _)] => formatter.write_str(name),
            _ => {
                let ends: Vec<_> = ends
                    .iter()
                    .map(|(name, count)| format!("{} {name}", format::number(*count as u64)))
                    .collect();
                formatter.write_str(&ends.join(", "))
            }
        }
    }
}

fn write(input: &Input, control: &Control) -> Result<Report, Problem> {
    let source = input.text("source");
    let encoding = charset::from_id(input.choice("encoding")).unwrap_or(UTF_8);
    let name = charset::name(encoding);
    let unified = || source.replace("\r\n", "\n").replace('\r', "\n");
    let text = match input.choice("line_ends") {
        "lf" => unified(),
        "crlf" => unified().replace('\n', "\r\n"),
        "cr" => unified().replace('\n', "\r"),
        _ => source.to_owned(),
    };
    let encoded = charset::encode(&text, encoding, control)?;
    let mut bytes = match mark(encoding).filter(|_| input.is_on("has_mark")) {
        Some(mark) => mark.to_vec(),
        None => Vec::new(),
    };
    bytes.extend(encoded.bytes);

    let (mut missing, mut similar) = (0, 0);
    let mut rows = Vec::new();
    if !encoded.changes.is_empty() {
        let (mut line, mut column) = (1, 0);
        // The positions belong to the text in the field.
        for character in source.chars() {
            column += 1;
            if let Some(change) = encoded.changes.get(&character) {
                match change {
                    None => missing += 1,
                    Some(_) => similar += 1,
                }
                if rows.len() < POSITIONS_LIMIT {
                    rows.push(vec![
                        Cell::from(character.to_string()),
                        Cell::from(format!("U+{:04X}", u32::from(character))),
                        Cell::ordered(format::number(line), line as f64),
                        Cell::ordered(format::number(column), column as f64),
                        change.map_or_else(
                            || Cell::from("missing").tone(Tone::Bad),
                            |change| Cell::from(change.to_string()).tone(Tone::Caution),
                        ),
                    ]);
                }
            }
            if character == '\n' {
                line += 1;
                column = 0;
            }
        }
    }
    let mut report = Report::new();
    if missing > 0 {
        let amount = format::count(missing, "character");
        let them = if missing == 1 { "it" } else { "them" };
        report = report.note(
            Tone::Caution,
            format!("{name} has no code for {amount}. The result does not contain {them}."),
        );
    }
    if similar > 0 {
        let amount = format::count(similar, "character");
        let ones = if similar == 1 {
            "a similar one"
        } else {
            "similar ones"
        };
        report = report.note(Tone::Caution, format!("{name} writes {amount} as {ones}."));
    }
    if !rows.is_empty() {
        report.push(Table {
            title: limited_title("Changed characters", missing + similar),
            columns: vec![
                Column::code("Character"),
                Column::code("Code point"),
                Column::number("Line"),
                Column::number("Column"),
                Column::code("Result"),
            ],
            rows,
        });
    }
    outcome::push_numbers(&mut report, &bytes);
    let size = format::bytes(bytes.len() as u64);
    report.push(Part::from(Download {
        file_name: "text.txt".to_owned(),
        content: bytes.into(),
        detail: format!("{name}, {size}"),
    }));
    Ok(report)
}

/// Returns the encoding of a file with text that is not UTF-8.
fn recognize(path: &Path) -> Option<&'static Encoding> {
    // Opening another type of file, such as a pipe, can wait without an end.
    if !fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut start = Vec::new();
    let file = fs::File::open(path).ok()?;
    file.take(RECOGNIZED_START as u64)
        .read_to_end(&mut start)
        .ok()?;
    if start.is_empty() || kind::from_signature(&start).is_some() {
        return None;
    }
    let is_part = start.len() == RECOGNIZED_START;
    let is_cut = |valid: usize| is_part && start.len() - valid < CHARACTER_LENGTH;
    match std::str::from_utf8(&start) {
        Err(error) if !is_cut(error.valid_up_to()) => {}
        // UTF-16 with ASCII characters also follows the rules of UTF-8.
        _ if start.contains(&0) => {}
        _ => return None,
    }
    let (encoding, _) = charset::detect(&start, is_part);
    if encoding == UTF_8 {
        return None;
    }
    let length = Encoding::for_bom(&start).map_or(0, |(_, length)| length);
    let control = Control::default();
    let decoded = charset::decode(&start[length..], length, encoding, &control).ok()?;
    let is_readable = decoded.errors.iter().all(|range| is_cut(range.start));
    let is_text = |c: char| !c.is_control() || matches!(c, '\t' | '\n' | '\r' | '\u{c}' | '\u{1b}');
    (is_readable && decoded.text.chars().all(is_text)).then_some(encoding)
}

#[cfg(test)]
mod tests {
    use kogu_tool::testing;

    use super::*;

    /// The output of the codec `cp932` in Python 3.15 for [`JAPANESE`].
    const SHIFT_JIS: &str = "82b182f182c982bf82cd814190a28a4581420d0a8365835883670a";
    const JAPANESE: &str = "こんにちは、世界。\r\nテスト\n";

    fn read(source: &str) -> Report {
        let input = Input::new("read").with("source", source);
        testing::run(&TextEncoding, input).unwrap()
    }

    fn write(source: &str, encoding: &'static str) -> Input {
        Input::new("write")
            .with("source", source)
            .with_choice("encoding", encoding)
    }

    fn file(input: Input) -> Vec<u8> {
        let report = testing::run(&TextEncoding, input).unwrap();
        let file = report.parts.iter().find_map(|part| match part {
            Part::Download(file) => Some(file.content.to_vec()),
            _ => None,
        });
        file.unwrap()
    }

    fn cautions(report: &Report) -> Vec<&str> {
        let notes = report.parts.iter().filter_map(|part| match part {
            Part::Note(note) if note.tone == Tone::Caution => Some(note.text.as_str()),
            _ => None,
        });
        notes.collect()
    }

    fn originals(report: &Report) -> Vec<&str> {
        let texts = report.parts.iter().filter_map(|part| match part {
            Part::Text(text) if text.title == "Original text" => Some(text.content.as_str()),
            _ => None,
        });
        texts.collect()
    }

    fn rows(report: &Report) -> Vec<Vec<&str>> {
        let table = report.parts.iter().find_map(|part| match part {
            Part::Table(table) => Some(table),
            _ => None,
        });
        let rows = table.unwrap().rows.iter();
        rows.map(|row| row.iter().map(|cell| cell.text.as_str()).collect())
            .collect()
    }

    #[test]
    fn bytes_become_a_text() {
        let report = read(SHIFT_JIS);
        assert_eq!(report.first_text(), JAPANESE);
        assert_eq!(report.fact("Encoding"), Some("Shift_JIS"));
        assert_eq!(report.fact("Byte order mark"), Some("No"));
        assert_eq!(report.fact("Line ends"), Some("1 CRLF, 1 LF"));
        assert_eq!(cautions(&report), ["The text has different line ends."]);
        // The bytes are `grüße` in UTF-8 with a byte order mark.
        let report = read("77u/Z3LDvMOfZQ==");
        assert_eq!(report.first_text(), "grüße");
        assert_eq!(report.fact("Byte order mark"), Some("Yes"));
        assert_eq!(report.fact("Line ends"), Some("None"));
        assert_eq!(report.fact("Characters"), Some("5"));
    }

    #[test]
    fn a_selected_encoding_has_wrong_bytes() {
        let input = Input::new("read")
            .with("source", "61ff62")
            .with_choice("encoding", "utf-8");
        let report = testing::run(&TextEncoding, input).unwrap();
        assert_eq!(report.first_text(), "a\u{fffd}b");
        assert_eq!(
            cautions(&report),
            ["1 part of the source is not text in UTF-8."]
        );
        assert_eq!(rows(&report), [["1", "ff"]]);
        // The mark belongs to another encoding.
        let input = Input::new("read")
            .with("source", "fffe6100")
            .with_choice("encoding", "utf-16be");
        let report = testing::run(&TextEncoding, input).unwrap();
        assert!(cautions(&report)[0].contains("UTF-16 LE"), "{report:?}");
    }

    #[test]
    fn a_wrong_text_shows_its_original() {
        let report = read("譁\u{fffd}ｭ怜喧縺代\u{fffd}繝\u{fffd}せ繝\u{fffd}");
        assert!(cautions(&report)[0].contains("Shift_JIS"));
        assert_eq!(originals(&report), ["\u{fffd}化け\u{fffd}"]);
        // `é` in UTF-8, read as Windows-1252, and saved as UTF-8 again.
        let report = read("436166c383c2a9");
        assert_eq!(report.first_text(), "CafÃ©");
        assert_eq!(originals(&report), ["Café"]);
    }

    #[test]
    fn a_source_without_bytes_is_a_problem() {
        let input = Input::new("read").with("source", "no bytes!");
        let problem = testing::run(&TextEncoding, input).unwrap_err();
        assert!(problem.place.is_some());
    }

    #[test]
    fn a_text_becomes_bytes() {
        assert_eq!(
            file(Input::new("write").with("source", "値")),
            "値".as_bytes()
        );
        let input = write("あ\n", "shift_jis").with_choice("line_ends", "crlf");
        assert_eq!(file(input), b"\x82\xa0\r\n");
        let input = write("a\r\nb\rc\nd", "utf-8").with_choice("line_ends", "lf");
        assert_eq!(file(input), b"a\nb\nc\nd");
        let input = write("a\r\nb\rc\nd", "utf-8").with_choice("line_ends", "cr");
        assert_eq!(file(input), b"a\rb\rc\rd");
        assert_eq!(file(write("a\r\nb\r", "utf-8")), b"a\r\nb\r");
        let input = write("あ", "utf-16le").with("has_mark", true);
        assert_eq!(file(input), b"\xff\xfe\x42\x30");
        let input = write("a", "utf-8").with("has_mark", true);
        assert_eq!(file(input), b"\xef\xbb\xbfa");
        // The window hides the switch for the encoding.
        let input = write("a", "shift_jis").with("has_mark", true);
        assert_eq!(file(input), b"a");
    }

    #[test]
    fn missing_characters_have_positions() {
        let report = testing::run(&TextEncoding, write("a🧰\n¥", "shift_jis")).unwrap();
        assert_eq!(
            cautions(&report),
            [
                "Shift_JIS has no code for 1 character. The result does not contain it.",
                "Shift_JIS writes 1 character as a similar one.",
            ]
        );
        assert_eq!(
            rows(&report),
            [
                ["🧰", "U+1F9F0", "1", "2", "missing"],
                ["¥", "U+00A5", "2", "1", "\\"],
            ]
        );
    }

    #[test]
    fn a_text_from_another_tool_is_for_the_second_mode() {
        let input = TextEncoding.receive(&"値".into()).unwrap();
        assert_eq!((input.mode(), input.text("source")), ("write", "値"));
    }

    #[test]
    fn the_start_page_knows_files_in_old_encodings() {
        let folder = tempfile::tempdir().unwrap();
        let recognized = |bytes: &[u8]| {
            let path = folder.path().join("a.txt");
            fs::write(&path, bytes).unwrap();
            let paths = [path];
            let found = TextEncoding.recognize(Clip::Paths(&paths))?;
            assert!(testing::run(&TextEncoding, found.input.clone()).is_ok());
            Some((found.confidence, found.description))
        };
        let japanese = data_encoding::HEXLOWER
            .decode(SHIFT_JIS.as_bytes())
            .unwrap();
        let likely = |text: &str| Some((Confidence::Likely, text.to_owned()));
        assert_eq!(recognized(&japanese), likely("Text in Shift_JIS"));
        // The start of the long file ends inside a character.
        let mut long = b"a".to_vec();
        // The output of the codec `cp932` in Python for two sentences.
        let sentences =
            "82b182f182c982bf82cd814190a28a4581428da193fa82cd97c782a293568b4382c582b78142";
        let sentences = data_encoding::HEXLOWER
            .decode(sentences.as_bytes())
            .unwrap();
        long.extend(sentences.repeat(10_000));
        assert_eq!(recognized(&long), likely("Text in Shift_JIS"));
        assert_eq!(recognized(b"\xff\xfea\0"), likely("Text in UTF-16 LE"));
        assert_eq!(recognized("値".repeat(100_000).as_bytes()), None);
        assert_eq!(recognized(b"abc"), None);
        assert_eq!(recognized(b""), None);
        assert_eq!(recognized(b"\x89PNG\r\n\x1a\n\0\0"), None);
        let noise: Vec<u8> = (0..=255).collect();
        assert_eq!(recognized(&noise), None);
        assert_eq!(
            TextEncoding.recognize(Clip::Paths(&[folder.path().to_owned()])),
            None
        );
    }
}
