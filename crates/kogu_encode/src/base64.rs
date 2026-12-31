//! The tool that writes bytes as Base64 and as similar texts, and reads them.

use kogu_tool::{
    Choice, Clip, Confidence, Content, Control, Fact, Field, Group, Info, Input, Language, Problem,
    Recognition, Report, Tool, format,
};

use crate::{
    codec::{self, Alphabet},
    kind,
    outcome::{self, SOURCE_LIMIT},
    percent,
};

static INFO: Info = Info {
    id: "base64",
    name: "Base64",
    summary: "Encode and decode Base64, Base32, Base58, Ascii85, and hexadecimal text",
    group: Group::Encode,
    keywords: &["base64", "base32", "base58", "ascii85", "hex", "data url"],
    icon: "binary",
    contacts: None,
};

const ENCODE: &str = "encode";
const DECODE: &str = "decode";
const MODES: &[Choice] = &[Choice::new(ENCODE, "Encode"), Choice::new(DECODE, "Decode")];

const ALPHABETS: &[Choice] = &[
    Alphabet::Base64.choice(),
    Alphabet::Base64Url.choice(),
    Alphabet::Base32.choice(),
    Alphabet::Base58.choice(),
    Alphabet::Ascii85.choice(),
    Alphabet::Hex.choice(),
];
const DETECT: &str = "detect";
const SOURCE_ALPHABETS: &[Choice] = &[
    Choice::new(DETECT, "Detect"),
    Alphabet::Base64.choice(),
    Alphabet::Base64Url.choice(),
    Alphabet::Base32.choice(),
    Alphabet::Base58.choice(),
    Alphabet::Ascii85.choice(),
    Alphabet::Hex.choice(),
];

const LINES: &[Choice] = &[
    Choice::new("one", "One line"),
    Choice::new("64", "64 characters"),
    Choice::new("76", "76 characters"),
];

/// The shortest text that the start page recognizes. A shorter word often follows the
/// rules by accident.
const RECOGNIZED_LENGTH: usize = 20;
/// The part of a long text that the start page decodes. The number is a multiple of the
/// group of each encoding.
const RECOGNIZED_START: usize = 61_440;
/// The part of a `data:` URL that contains its type.
const DATA_URL_START: usize = 1024;

/// Writes bytes as Base64 and as similar texts, and reads them.
#[derive(Debug)]
pub struct Base64;

impl Tool for Base64 {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn modes(&self) -> &'static [Choice] {
        MODES
    }

    fn fields(&self, input: &Input) -> Vec<Field> {
        if input.mode() == DECODE {
            return vec![
                Field::text("source", "Encoded text", Language::Plain)
                    .hint("Paste Base64, a data URL, or another encoded text"),
                Field::choice("alphabet", "Encoding", SOURCE_ALPHABETS),
            ];
        }
        let mut fields = vec![
            Field::content("source", "Source", Language::Plain).hint("Type a text or drop a file"),
            Field::choice("alphabet", "Encoding", ALPHABETS),
        ];
        let alphabet = Alphabet::from_id(input.choice("alphabet")).unwrap_or(Alphabet::Base64);
        let is_data_url = is_data_url(input, alphabet);
        if !is_data_url {
            fields.push(Field::choice("lines", "Lines", LINES));
        }
        if alphabet.has_padding() && !is_data_url {
            fields.push(Field::switch("has_padding", "Padding", true));
        }
        if alphabet == Alphabet::Base64 {
            fields.push(Field::switch("is_data_url", "Data URL", false));
        }
        fields
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        if input.mode() == DECODE {
            decode(input, control)
        } else {
            encode(input, control)
        }
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Text(text) = clip else {
            return None;
        };
        let (confidence, description) = recognize(text)?;
        let input = Input::new(DECODE)
            .with("source", text)
            .with_choice("alphabet", DETECT);
        Some(Recognition::new(confidence, description, input))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        let source = if mode == DECODE {
            "QSB0b29sYm94IGZvciBkZXZlbG9wZXJzIPCfp7A="
        } else {
            "A toolbox for developers 🧰"
        };
        Some(Input::new(mode).with("source", source))
    }
}

/// Returns whether the result is a `data:` URL. The switch keeps its state while the
/// window hides it.
fn is_data_url(input: &Input, alphabet: Alphabet) -> bool {
    alphabet == Alphabet::Base64 && input.is_on("is_data_url")
}

fn encode(input: &Input, control: &Control) -> Result<Report, Problem> {
    let source = input.content("source");
    let bytes = source.bytes(SOURCE_LIMIT)?;
    let alphabet = Alphabet::from_id(input.choice("alphabet")).unwrap_or(Alphabet::Base64);
    let encoded = if is_data_url(input, alphabet) {
        let extension = match source {
            Content::File(path) => path.extension().and_then(|name| name.to_str()),
            Content::Text(_) => None,
        };
        let media_type = kind::media_type(&bytes, extension);
        let encoded = codec::encode(&bytes, alphabet, true, control)?;
        format!("data:{media_type};base64,{encoded}")
    } else {
        let encoded = codec::encode(&bytes, alphabet, input.is_on("has_padding"), control)?;
        match input.choice("lines").parse() {
            Ok(length) => wrap(&encoded, length),
            Err(_) => encoded,
        }
    };
    let facts = vec![
        Fact::new("Source", format::bytes(bytes.len() as u64)),
        Fact::new("Result", format::bytes(encoded.len() as u64)),
    ];
    let mut report = Report::new();
    outcome::push_text(
        &mut report,
        alphabet.choice().label,
        encoded,
        Language::Plain,
        "encoded",
    );
    Ok(report.facts("Size", facts))
}

/// Divides an ASCII text into lines with the same length.
fn wrap(text: &str, length: usize) -> String {
    let mut wrapped = String::with_capacity(text.len() + text.len() / length + 1);
    for (index, character) in text.chars().enumerate() {
        if index > 0 && index % length == 0 {
            wrapped.push('\n');
        }
        wrapped.push(character);
    }
    wrapped
}

/// The parts of a `data:` URL.
struct DataUrl<'a> {
    media_type: &'a str,
    is_base64: bool,
    /// The position of the data in the text.
    start: usize,
}

/// Returns the parts of a `data:` URL, or `None` for another text.
fn data_url(text: &str) -> Option<DataUrl<'_>> {
    let start = text.len() - text.trim_start().len();
    let scheme = text.get(start..start + 5)?;
    if !scheme.eq_ignore_ascii_case("data:") {
        return None;
    }
    let head = &text[start + 5..];
    let head = &head[..head.floor_char_boundary(DATA_URL_START)];
    let comma = head.find(',')?;
    let head = head[..comma].trim();
    let base64 = head.len().checked_sub(";base64".len());
    let base64 = base64.filter(|at| {
        head.get(*at..)
            .is_some_and(|end| end.eq_ignore_ascii_case(";base64"))
    });
    Some(DataUrl {
        media_type: base64.map_or(head, |at| &head[..at]).trim(),
        is_base64: base64.is_some(),
        start: start + 5 + comma + 1,
    })
}

fn decode(input: &Input, control: &Control) -> Result<Report, Problem> {
    let text = input.text("source");
    let selected = Alphabet::from_id(input.choice("alphabet"));
    let mut facts = Vec::new();
    let bytes = if let Some(url) = data_url(text) {
        facts.push(Fact::new("Encoding", "Data URL"));
        let declared = if url.media_type.is_empty() {
            // RFC 2397 defines the default.
            "text/plain;charset=US-ASCII"
        } else {
            url.media_type
        };
        facts.push(Fact::new("Declared type", declared));
        decode_data_url(&text[url.start..], &url, control)?
    } else if text.trim_start().starts_with("data:") {
        return Err(
            Problem::new("The data URL has no comma between its type and its data.")
                .hint("Copy the complete URL.")
                .in_field("source"),
        );
    } else {
        let alphabet = selected.unwrap_or_else(|| codec::detect(text, &Alphabet::ALL));
        let bytes = codec::decode(text, alphabet, control)?;
        let fact = Fact::new("Encoding", alphabet.choice().label);
        facts.push(if selected.is_none() {
            fact.note("detected")
        } else {
            fact
        });
        bytes
    };
    if bytes.is_empty() {
        return Err(Problem::new("The text contains no bytes.")
            .hint("Paste the encoded text.")
            .in_field("source"));
    }
    facts.push(Fact::new("Type", kind::of(&bytes).name));
    facts.push(Fact::new("Size", format::bytes(bytes.len() as u64)));
    let mut report = Report::new();
    outcome::push_bytes(&mut report, "Content", "decoded", &bytes);
    // The information about the content follows the text or the image.
    let is_visible = report.parts.len() > 2;
    let position = usize::from(is_visible);
    let information = Report::new().facts("Information", facts);
    report.parts.splice(position..position, information.parts);
    Ok(report)
}

fn decode_data_url(data: &str, url: &DataUrl<'_>, control: &Control) -> Result<Vec<u8>, Problem> {
    if !url.is_base64 {
        return Ok(percent::decode(data, false).bytes);
    }
    if data.contains('%') {
        // The positions in the decoded text differ from the positions in the source.
        let data = percent::decode(data, false).bytes;
        let data = String::from_utf8_lossy(&data);
        return codec::decode(&data, Alphabet::Base64, control).map_err(|mut problem| {
            problem.place = None;
            problem
        });
    }
    codec::decode(data, Alphabet::Base64, control).map_err(|mut problem| {
        problem.place = problem
            .place
            .map(|place| place.start + url.start..place.end + url.start);
        problem
    })
}

/// Returns what an encoded text contains.
fn recognize(text: &str) -> Option<(Confidence, String)> {
    let sample = |text: &str| -> String {
        let start = &text[..text.floor_char_boundary(RECOGNIZED_START * 2)];
        let characters = start.chars().filter(|c| !matches!(c, '\r' | '\n'));
        characters.take(RECOGNIZED_START).collect()
    };
    let decode = |text: &str, alphabet| codec::decode(text, alphabet, &Control::default()).ok();
    if let Some(url) = data_url(text) {
        let data = &text[url.start..];
        let is_complete = url.is_base64
            && data
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"+/=%-_ \r\n".contains(&c));
        let start = sample(data);
        if !is_complete || start.is_empty() {
            return None;
        }
        let bytes = decode(&start, Alphabet::Base64)?;
        let name = kind_name(&bytes);
        return Some((Confidence::Certain, format!("Data URL, {name}")));
    }
    if text.len() < RECOGNIZED_LENGTH {
        return None;
    }
    let start = sample(text);
    let is_encoded = |c: u8| c.is_ascii_alphanumeric() || b"+/=-_".contains(&c);
    if !start.bytes().all(is_encoded) || start.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let is_part = start.len() == RECOGNIZED_START;
    let candidates = [
        Alphabet::Hex,
        Alphabet::Base32,
        Alphabet::Base64,
        Alphabet::Base64Url,
    ];
    let alphabet = codec::detect(&start, &candidates);
    let bytes = decode(&start, alphabet)?;
    if !codec::is_known(&bytes, is_part) {
        return None;
    }
    let label = alphabet.choice().label;
    let description = format!("{label}, {}", kind_name(&bytes));
    Some((Confidence::Likely, description))
}

/// Returns the name of a type inside a phrase.
fn kind_name(bytes: &[u8]) -> &'static str {
    match kind::of(bytes).name {
        "Text" => "text",
        "Binary data" => "binary data",
        name => name,
    }
}

#[cfg(test)]
mod tests {
    use kogu_tool::{Part, testing};

    use super::*;

    /// A PNG image with one pixel. The bytes are from the module `zlib` of Python 3.15.
    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGNIOM8AAALCATCP8EAYAAAAAElFTkSuQmCC";

    fn encode(input: Input) -> Report {
        testing::run(&Base64, input).unwrap()
    }

    fn decode(text: &str) -> Result<Report, Problem> {
        testing::run(&Base64, Input::new("decode").with("source", text))
    }

    #[test]
    fn the_first_result_is_base64() {
        let report = encode(Input::new("encode").with("source", "Kogu"));
        // The value is the output of `openssl base64`.
        assert_eq!(report.first_text(), "S29ndQ==");
        assert_eq!(report.fact("Source"), Some("4 bytes"));
    }

    #[test]
    fn long_results_have_lines() {
        let input = Input::new("encode")
            .with("source", "a".repeat(100))
            .with_choice("lines", "76");
        let report = encode(input);
        let lengths: Vec<_> = report.first_text().lines().map(str::len).collect();
        assert_eq!(lengths, [76, 60]);
    }

    #[test]
    fn a_data_url_has_the_type_of_the_content() {
        let url = |text: &str| {
            let input = Input::new("encode")
                .with("source", text)
                .with("is_data_url", true);
            encode(input).first_text().to_owned()
        };
        assert_eq!(url("{}"), "data:application/json;base64,e30=");
        assert_eq!(url("値"), "data:text/plain;charset=utf-8;base64,5YCk");
        let fields = |input: Input| {
            let input = testing::complete(&Base64, input);
            let fields = Base64.fields(&input);
            fields.iter().map(|field| field.id).collect::<Vec<_>>()
        };
        let input = Input::new("encode").with("is_data_url", true);
        assert_eq!(fields(input), ["source", "alphabet", "is_data_url"]);
        let input = Input::new("encode").with_choice("alphabet", "hex");
        assert_eq!(fields(input), ["source", "alphabet", "lines"]);
    }

    #[test]
    fn a_hidden_switch_has_no_effect() {
        let input = Input::new("encode")
            .with("source", "a")
            .with("is_data_url", true)
            .with_choice("alphabet", "hex");
        assert_eq!(encode(input).first_text(), "61");
    }

    #[test]
    fn a_file_keeps_its_bytes() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("style.css");
        std::fs::write(&file, b"a{}").unwrap();
        let input = Input::new("encode")
            .with("source", vec![file])
            .with("is_data_url", true);
        assert_eq!(encode(input).first_text(), "data:text/css;base64,YXt9");
    }

    #[test]
    fn a_decoded_text_is_first() {
        let report = decode("S29ndSDjga/pgZPlhbfnrrHjgafjgZkg8J+nsAo").unwrap();
        assert_eq!(report.first_text(), "Kogu は道具箱です 🧰\n");
        assert_eq!(report.fact("Encoding"), Some("Base64"));
        assert_eq!(report.fact("Type"), Some("Text"));
    }

    #[test]
    fn a_decoded_image_is_a_picture() {
        for text in [PNG.to_owned(), format!("data:image/png;base64,{PNG}")] {
            let report = decode(&text).unwrap();
            assert_eq!(report.fact("Type"), Some("PNG image"));
            let has = |is_part: fn(&Part) -> bool| report.parts.iter().any(is_part);
            assert!(has(|part| matches!(part, Part::Picture(_))));
            assert!(has(|part| matches!(part, Part::Bytes(_))));
            let file = report.parts.iter().find_map(|part| match part {
                Part::Download(file) => Some(file),
                _ => None,
            });
            assert_eq!(file.unwrap().file_name, "decoded.png");
        }
    }

    #[test]
    fn a_data_url_can_have_percent_signs() {
        let report = decode("data:image/svg+xml,%3Csvg%2F%3E").unwrap();
        assert_eq!(report.first_text(), "<svg/>");
        let report = decode("DATA:text/plain;charset=utf-8;BASE64, S29n%64Q==").unwrap();
        assert_eq!(report.first_text(), "Kogu");
        assert_eq!(
            report.fact("Declared type"),
            Some("text/plain;charset=utf-8")
        );
        assert!(decode("data:nothing").is_err());
    }

    #[test]
    fn the_position_of_a_problem_belongs_to_the_source() {
        let problem = decode("data:text/plain;base64,Zm!v").unwrap_err();
        assert_eq!(problem.place, Some(25..26));
        assert_eq!(problem.field, Some("source"));
    }

    fn recognized(text: &str) -> Option<(Confidence, String)> {
        let found = Base64.recognize(Clip::Text(text))?;
        assert_eq!(found.input.mode(), "decode");
        assert_eq!(found.input.text("source"), text);
        assert!(testing::run(&Base64, found.input).is_ok());
        Some((found.confidence, found.description))
    }

    #[test]
    fn the_start_page_knows_encoded_values() {
        let url = recognized(&format!("data:image/png;base64,{PNG}")).unwrap();
        assert_eq!(url, (Confidence::Certain, "Data URL, PNG image".to_owned()));
        let png = recognized(PNG).unwrap();
        assert_eq!(png, (Confidence::Likely, "Base64, PNG image".to_owned()));
        let text = recognized("S29ndSDjga/pgZPlhbfnrrHjgafjgZkg8J+nsAo=").unwrap();
        assert_eq!(text.1, "Base64, text");
        let hex = recognized("4b6f677520e381afe98193e585b7e7aeb1").unwrap();
        assert_eq!(hex.1, "Hexadecimal, text");
        let long = recognized(&"S29n".repeat(100_000)).unwrap();
        assert_eq!(long.0, Confidence::Likely);
    }

    #[test]
    fn other_values_are_unknown() {
        for text in [
            "S29ndQ==",
            "internationalization",
            "a long sentence with several words",
            "3026c0b84126c858a82b13bf1315d0f204b6673f",
            "f81d4fae-7dec-11d0-a765-00a0c91e6bf6",
            "33333333333333333333",
            "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJl",
            "-----BEGIN PUBLIC KEY-----",
            "data:text/plain,abc",
            "data:text/plain;base64,!!!",
            "ABCDEFGHIJKLMNOPQRSTUVWXYZ",
        ] {
            assert_eq!(recognized(text), None, "{text}");
        }
    }
}
