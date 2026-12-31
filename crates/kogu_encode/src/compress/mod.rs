//! The tool that compresses data and expands it.

mod method;

use std::path::{Path, PathBuf};

use kogu_tool::{
    Cell, Choice, Clip, Column, Confidence, Content, Control, Download, Fact, Field, Group, Info,
    Input, Language, Meter, Problem, Progress, Recognition, Report, Start, Table, Tone, Tool,
    Trigger, format,
};

use crate::{
    codec::{self, Alphabet},
    kind,
    outcome::{self, SOURCE_LIMIT},
};
use method::{Expanded, Level, Method};

static INFO: Info = Info {
    id: "compress",
    name: "Compress",
    summary: "Compress and expand gzip, Brotli, Zstandard, and zlib data",
    group: Group::Encode,
    keywords: &[
        "gzip",
        "gunzip",
        "brotli",
        "zstd",
        "zstandard",
        "zlib",
        "deflate",
        "inflate",
        "decompress",
    ],
    icon: "file-archive",
    contacts: None,
};

const COMPRESS: &str = "compress";
const EXPAND: &str = "expand";
const MODES: &[Choice] = &[
    Choice::new(COMPRESS, "Compress"),
    Choice::new(EXPAND, "Expand"),
];

const METHODS: &[Choice] = &[
    Method::Gzip.choice(),
    Method::Zlib.choice(),
    Method::Deflate.choice(),
    Method::Brotli.choice(),
    Method::Zstd.choice(),
];
const DETECT: &str = "detect";
const SOURCE_METHODS: &[Choice] = &[
    Choice::new(DETECT, "Detect"),
    Method::Gzip.choice(),
    Method::Zlib.choice(),
    Method::Deflate.choice(),
    Method::Brotli.choice(),
    Method::Zstd.choice(),
];

const LEVELS: &[Choice] = &[
    Choice::new("fast", "Fast"),
    Choice::new("normal", "Normal"),
    Choice::new("best", "Best"),
];
const FORMS: &[Choice] = &[Alphabet::Base64.choice(), Alphabet::Hex.choice()];

/// The longest result of an expansion, in bytes. Some compressed data becomes a thousand
/// times longer.
const EXPANDED_LIMIT: usize = 200_000_000;
/// The longest text that the level `Best` compresses after each change, in bytes. All
/// formats together need about 2 seconds for a megabyte.
const LIVE_LIMIT: usize = 300_000;
/// The start of gzip data in Base64.
const GZIP_BASE64: &str = "H4sI";
/// The part of a long text that the start page examines, in bytes.
const RECOGNIZED_START: usize = 65_536;
/// The length of the longest signature at the start of a file, in bytes.
const SIGNATURE: u64 = 4;
/// The shortest gzip data has 20 bytes, and Base64 writes them with 28 characters.
const GZIP_BASE64_LENGTH: usize = 28;

/// Compresses data and expands it.
#[derive(Debug)]
pub struct Compress;

impl Tool for Compress {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn modes(&self) -> &'static [Choice] {
        MODES
    }

    fn fields(&self, input: &Input) -> Vec<Field> {
        if input.mode() == EXPAND {
            return vec![
                Field::content("source", "Compressed data", Language::Plain)
                    .hint("Paste Base64 or hexadecimal text, or drop a file"),
                Field::choice("algorithm", "Format", SOURCE_METHODS),
            ];
        }
        vec![
            Field::content("source", "Source", Language::Plain).hint("Type a text or drop a file"),
            Field::choice("algorithm", "Format", METHODS),
            Field::choice("level", "Level", LEVELS).preselect("normal"),
            Field::choice("as", "Result", FORMS),
        ]
    }

    fn trigger(&self, input: &Input) -> Trigger {
        let is_long = match input.content("source") {
            Content::File(_) => true,
            Content::Text(text) => input.choice("level") == "best" && text.len() > LIVE_LIMIT,
        };
        if input.mode() == COMPRESS && is_long {
            Trigger::Request { label: "Compress" }
        } else {
            Trigger::Live
        }
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        if input.mode() == EXPAND {
            expand(input, control)
        } else {
            compress(input, control)
        }
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let input = Input::new(EXPAND).with_choice("algorithm", DETECT);
        let (input, description) = match clip {
            Clip::Text(text) => {
                let start = &text.as_bytes()[..text.len().min(RECOGNIZED_START)];
                let is_base64 =
                    |byte: &u8| byte.is_ascii_alphanumeric() || b"+/=\r\n".contains(byte);
                let is_gzip = text.starts_with(GZIP_BASE64)
                    && text.len() >= GZIP_BASE64_LENGTH
                    && start.iter().all(is_base64);
                let description = is_gzip.then(|| "gzip data in Base64".to_owned())?;
                (input.with("source", text), description)
            }
            Clip::Paths([path]) => {
                let method = file_method(path, Start::read(path, SIGNATURE)?)?;
                let name = method.choice().label;
                let input = input.with("source", vec![PathBuf::from(path)]);
                (input, format!("{name} file"))
            }
            _ => return None,
        };
        Some(Recognition::new(Confidence::Certain, description, input))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        let source = if mode == EXPAND {
            EXAMPLE
        } else {
            "2026-12-31 09:00 INFO request finished in 12 ms\n2026-12-31 09:01 INFO request finished in 14 ms\n2026-12-31 09:02 INFO request finished in 11 ms\n2026-12-31 09:03 WARN request finished in 950 ms\n"
        };
        Some(Input::new(mode).with("source", source))
    }
}

/// The output of the module `gzip` in Python for an invented log.
const EXAMPLE: &str = "H4sIAAAAAAAA/zMyMDLTNTTSNTZUMLC0MjBQ8PRz81coSi0sTS0uUUjLzMsszkhNUcjMUzA0Usgt5jJCVW+IR70JFvVGeNQbYlFvrBDuGOSHVb2lqQFIAwAA/yH1wQAAAA==";

/// Returns the format of a file. Only the name can show the format if the content is not on
/// this Mac.
fn file_method(path: &Path, start: Start) -> Option<Method> {
    match start {
        Start::Content(start) => Method::from_signature(&start),
        Start::CloudOnly => {
            let extension = path.extension()?.to_str()?.to_ascii_lowercase();
            // The start page knows only the formats with a signature.
            [Method::Gzip, Method::Zstd]
                .into_iter()
                .find(|method| method.extension() == extension)
        }
    }
}

fn compress(input: &Input, control: &Control) -> Result<Report, Problem> {
    let source = input.content("source");
    let bytes = source.bytes(SOURCE_LIMIT)?;
    let selected = Method::from_id(input.choice("algorithm")).unwrap_or(Method::Gzip);
    let level = match input.choice("level") {
        "fast" => Level::Fast,
        "best" => Level::Best,
        _ => Level::Normal,
    };
    let total = bytes.len() * Method::ALL.len();
    let mut compressed = Vec::new();
    let mut rows = Vec::new();
    for (index, method) in Method::ALL.into_iter().enumerate() {
        let label = method.choice().label;
        let content = method.compress(&bytes, level, control, |done| {
            control.report(Progress {
                done: (index * bytes.len() + done) as u64,
                total: Some(total as u64),
                text: label.to_owned(),
            });
        })?;
        let size = content.len();
        let share = share(size, bytes.len());
        rows.push(vec![
            Cell::from(label),
            Cell::ordered(format::bytes(size as u64), size as f64),
            Cell::ordered(percent(share), share),
        ]);
        if method == selected {
            compressed = content;
        }
    }
    let size = compressed.len();
    let share = share(size, bytes.len());
    let mut report = Report::new().with(Meter {
        title: "Size".to_owned(),
        share: share.min(1.0) as f32,
        value: format!(
            "{} of {}, {}",
            format::bytes(size as u64),
            format::bytes(bytes.len() as u64),
            percent(share)
        ),
        tone: if share < 1.0 {
            Tone::Good
        } else {
            Tone::Caution
        },
    });
    if share >= 1.0 {
        report = report.note(
            Tone::Caution,
            "The compressed data is not shorter than the source.",
        );
    }
    let form = Alphabet::from_id(input.choice("as")).unwrap_or(Alphabet::Base64);
    let text = codec::encode(&compressed, form, true, control)?;
    let title = form.choice().label;
    outcome::push_text(&mut report, title, text, Language::Plain, "compressed");
    let name = match source {
        Content::File(path) => format::file_name(path),
        Content::Text(_) => "compressed".to_owned(),
    };
    report.push(Download {
        file_name: format!("{name}.{}", selected.extension()),
        content: compressed.into(),
        detail: format!(
            "{}, {}",
            selected.choice().label,
            format::bytes(size as u64)
        ),
    });
    report.push(Table {
        title: "Comparison".to_owned(),
        columns: vec![
            Column::new("Format"),
            Column::number("Size"),
            Column::number("Part of the source"),
        ],
        rows,
    });
    Ok(report)
}

/// Returns the part of the source as a number. Compressed data of an empty source is
/// longer than the source.
fn share(size: usize, source: usize) -> f64 {
    if source == 0 {
        1.0
    } else {
        size as f64 / source as f64
    }
}

fn percent(share: f64) -> String {
    format!("{:.1}%", share * 100.0)
}

fn expand(input: &Input, control: &Control) -> Result<Report, Problem> {
    let source = input.content("source");
    let bytes = match source {
        Content::File(_) => source.bytes(SOURCE_LIMIT)?.into_owned(),
        Content::Text(text) => {
            let alphabet = codec::detect(text, &[Alphabet::Hex, Alphabet::Base64]);
            codec::decode(text, alphabet, control)?
        }
    };
    let selected = Method::from_id(input.choice("algorithm"));
    let (method, expanded) = match selected {
        Some(method) => (method, method.expand(&bytes, EXPANDED_LIMIT, control)?),
        None => detect(&bytes, control)?,
    };
    let mut report = Report::new();
    let size = expanded.content.len();
    if expanded.is_cut {
        report = report.note(
            Tone::Caution,
            format!(
                "The data is longer than {}. The result contains only the start.",
                format::bytes(EXPANDED_LIMIT as u64)
            ),
        );
    }
    if expanded.unused > 0 {
        report = report.note(
            Tone::Caution,
            format!(
                "The source has {} after the end of the compressed data.",
                format::count(expanded.unused, "byte")
            ),
        );
    }
    let format = Fact::new("Format", method.choice().label);
    let mut facts = vec![
        if selected.is_none() {
            format.note("detected")
        } else {
            format
        },
        Fact::new("Type", kind::of(&expanded.content).name),
        Fact::new("Compressed size", format::bytes(bytes.len() as u64)),
        Fact::new("Size", format::bytes(size as u64)),
    ];
    if let Some(name) = &expanded.name {
        facts.push(Fact::new("File name", name.as_str()));
    }
    if size == 0 {
        report = report.note(Tone::Plain, "The compressed data has no content.");
        return Ok(report.facts("Information", facts));
    }
    let file = match source {
        Content::File(path) => Some(format::file_name(path)),
        Content::Text(_) => None,
    };
    let name = expanded_name(expanded.name.as_deref(), file.as_deref());
    // The content is first, and the information follows it.
    let mut content = Report::new();
    outcome::push_bytes(&mut content, "Content", &name, &expanded.content);
    let mut parts = content.parts;
    let position = parts.len().saturating_sub(2);
    parts.splice(
        position..position,
        Report::new().facts("Information", facts).parts,
    );
    report.parts.extend(parts);
    Ok(report)
}

/// Finds the format of compressed data. Zlib, Deflate, and Brotli have no signature, so
/// the function expands the data with each of them. A readable result decides.
fn detect(bytes: &[u8], control: &Control) -> Result<(Method, Expanded), Problem> {
    if let Some(method) = Method::from_signature(bytes) {
        return Ok((method, method.expand(bytes, EXPANDED_LIMIT, control)?));
    }
    if let Some(kind) = kind::from_signature(bytes) {
        return Err(Problem::new(format!(
            "The source is not compressed data for the tool. It has the type {}.",
            kind.name
        ))
        .hint("Open the file with a program for the type.")
        .in_field("source"));
    }
    let mut found: Option<(Method, Expanded)> = None;
    for method in [Method::Zlib, Method::Brotli, Method::Deflate] {
        let expanded = match method.expand(bytes, EXPANDED_LIMIT, control) {
            Ok(expanded) if expanded.unused == 0 && !expanded.content.is_empty() => expanded,
            Err(problem) if problem.is_canceled() => return Err(problem),
            _ => continue,
        };
        // Zlib data ends with a checksum, so the format is correct.
        if method == Method::Zlib || codec::is_known(&expanded.content, expanded.is_cut) {
            return Ok((method, expanded));
        }
        found.get_or_insert((method, expanded));
    }
    found.ok_or_else(|| {
        Problem::new("The data has no known compressed format.")
            .hint("Select the format to see what is wrong with the data.")
            .in_field("source")
    })
}

/// Returns the name for the expanded file: the name in the data, or the name of the source
/// without the last extension.
fn expanded_name(header: Option<&str>, file: Option<&str>) -> String {
    // The data can come from another person, so a folder in the name has no effect.
    let header = header
        .and_then(|name| name.rsplit(['/', '\\']).next())
        .map(|name| name.replace(char::is_control, ""))
        .filter(|name| !name.trim_matches('.').is_empty());
    if let Some(name) = header {
        return name;
    }
    let name = file.and_then(|file| {
        let (name, extension) = file.rsplit_once('.')?;
        let extension = extension.to_ascii_lowercase();
        let is_archive = matches!(extension.as_str(), "tgz" | "tzst");
        let is_method = Method::ALL
            .iter()
            .any(|method| method.extension() == extension);
        match name {
            "" => None,
            _ if is_archive => Some(format!("{name}.tar")),
            _ => is_method.then(|| name.to_owned()),
        }
    });
    name.unwrap_or_else(|| "expanded".to_owned())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use kogu_tool::{Part, testing};

    use super::*;

    /// The output of `gzip` in Python 3.15 for `Kogu は道具箱です。` and an end of a line.
    const GZIP: &str = "H4sIAAAAAAAA//POTy9VeNy4/mXj5Ket25+v2/i4cfnjxpmPG5q4AGPaOoobAAAA";
    const TEXT: &str = "Kogu は道具箱です。\n";

    fn compress(input: Input) -> Report {
        testing::run(&Compress, input).unwrap()
    }

    fn expand(source: &str) -> Result<Report, Problem> {
        testing::run(&Compress, Input::new("expand").with("source", source))
    }

    fn file(report: &Report) -> &Download {
        let file = report.parts.iter().find_map(|part| match part {
            Part::Download(file) => Some(file),
            _ => None,
        });
        file.unwrap()
    }

    #[test]
    fn a_text_becomes_gzip_and_back() {
        let source = TEXT.repeat(20);
        let report = compress(Input::new("compress").with("source", source.as_str()));
        let Part::Meter(meter) = &report.parts[0] else {
            panic!("{report:?}");
        };
        assert!(meter.share < 0.2, "{meter:?}");
        assert_eq!(meter.tone, Tone::Good);
        assert!(report.first_text().starts_with("H4sI"));
        assert_eq!(file(&report).file_name, "compressed.gz");
        let expanded = expand(report.first_text()).unwrap();
        assert_eq!(expanded.first_text(), source);
        assert_eq!(expanded.fact("Format"), Some("gzip"));
        let Some(Part::Table(table)) = report.parts.last() else {
            panic!("{report:?}");
        };
        assert_eq!(table.rows.len(), 5);
        assert_eq!(table.rows[0][0].text, "gzip");
    }

    #[test]
    fn a_short_text_becomes_longer() {
        let input = Input::new("compress")
            .with("source", "a")
            .with_choice("as", "hex");
        let report = compress(input);
        assert!(report.first_text().starts_with("1f8b08"));
        let Part::Meter(meter) = &report.parts[0] else {
            panic!("{report:?}");
        };
        assert_eq!((meter.tone, meter.share), (Tone::Caution, 1.0));
    }

    #[test]
    fn long_work_starts_after_a_click() {
        let trigger = |input: Input| Compress.trigger(&testing::complete(&Compress, input));
        let short = Input::new("compress").with("source", "a");
        let long = Input::new("compress").with("source", "a".repeat(1_000_000));
        let path = Input::new("compress").with("source", vec![PathBuf::from("/a")]);
        let request = Trigger::Request { label: "Compress" };
        assert_eq!(
            trigger(short.clone().with_choice("level", "best")),
            Trigger::Live
        );
        assert_eq!(trigger(long.clone()), Trigger::Live);
        assert_eq!(trigger(long.with_choice("level", "best")), request);
        assert_eq!(trigger(path), request);
        let path = Input::new("expand").with("source", vec![PathBuf::from("/a")]);
        assert_eq!(trigger(path), Trigger::Live);
    }

    #[test]
    fn the_tool_detects_each_format() {
        let source = TEXT.repeat(20);
        for method in Method::ALL {
            for form in ["base64", "hex"] {
                let input = Input::new("compress")
                    .with("source", source.as_str())
                    .with_choice("algorithm", method.choice().id)
                    .with_choice("as", form);
                let report = expand(compress(input).first_text()).unwrap();
                assert_eq!(report.first_text(), source, "{method:?}");
                assert_eq!(report.fact("Format"), Some(method.choice().label));
            }
        }
    }

    #[test]
    fn other_data_is_a_problem() {
        let problem = expand("S29ndQ==").unwrap_err();
        assert_eq!(problem.message, "The data has no known compressed format.");
        let problem = expand("no Base64!").unwrap_err();
        assert!(problem.place.is_some());
        // The first bytes of a ZIP archive.
        let problem = expand("UEsDBBQAAAAIAA==").unwrap_err();
        assert!(
            problem.message.contains("ZIP archive"),
            "{}",
            problem.message
        );
        let input = Input::new("expand")
            .with("source", GZIP)
            .with_choice("algorithm", "zstd");
        let problem = testing::run(&Compress, input).unwrap_err();
        assert!(problem.message.contains("Zstandard"), "{}", problem.message);
    }

    #[test]
    fn a_file_keeps_its_name() {
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("notes.txt");
        fs::write(&source, TEXT).unwrap();
        let input = Input::new("compress").with("source", vec![source]);
        let report = compress(input);
        assert_eq!(file(&report).file_name, "notes.txt.gz");
        let source = folder.path().join("notes.txt.gz");
        fs::write(&source, &file(&report).content).unwrap();
        let input = Input::new("expand").with("source", vec![source.clone()]);
        let report = testing::run(&Compress, input).unwrap();
        assert_eq!(file(&report).file_name, "notes.txt");
        assert_eq!(report.first_text(), TEXT);

        let clip = [source];
        let found = Compress.recognize(Clip::Paths(&clip)).unwrap();
        assert_eq!(found.confidence, Confidence::Certain);
        assert!(testing::run(&Compress, found.input).is_ok());
        let other = [folder.path().join("notes.txt")];
        assert_eq!(Compress.recognize(Clip::Paths(&other)), None);
        let other = [folder.path().to_owned()];
        assert_eq!(Compress.recognize(Clip::Paths(&other)), None);
    }

    #[test]
    fn a_name_shows_the_format_of_a_file_without_its_content() {
        let method = |name: &str| file_method(Path::new(name), Start::CloudOnly);
        assert_eq!(method("/a/notes.txt.GZ"), Some(Method::Gzip));
        assert_eq!(method("/a/notes.zst"), Some(Method::Zstd));
        assert_eq!(method("/a/notes.txt"), None);
        assert_eq!(method("/a/gz"), None);
    }

    #[test]
    fn a_name_has_no_folder() {
        assert_eq!(expanded_name(Some("../../a.txt"), None), "a.txt");
        assert_eq!(expanded_name(Some("a/"), None), "expanded");
        assert_eq!(expanded_name(None, Some("a.tgz")), "a.tar");
        assert_eq!(expanded_name(None, Some("a.tar.zst")), "a.tar");
        assert_eq!(expanded_name(None, Some("a.bin")), "expanded");
        assert_eq!(expanded_name(None, Some(".gz")), "expanded");
    }

    #[test]
    fn the_start_page_knows_gzip() {
        let found = Compress.recognize(Clip::Text(GZIP)).unwrap();
        assert_eq!(found.confidence, Confidence::Certain);
        assert_eq!(found.description, "gzip data in Base64");
        assert_eq!(
            testing::run(&Compress, found.input).unwrap().first_text(),
            TEXT
        );
        for text in [
            "H4sI",
            "H4sI is the start of gzip data",
            "H4sJAAAAAAAA//POTy9VeNy4/mXj",
        ] {
            assert_eq!(Compress.recognize(Clip::Text(text)), None, "{text}");
        }
    }
}
