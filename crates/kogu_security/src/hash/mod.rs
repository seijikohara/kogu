//! The tool that calculates and compares hashes.

mod files;
mod method;
mod reader;
mod sums;
#[cfg(test)]
mod tests;

use kogu_tool::{
    Choice, Clip, Confidence, Content, Control, Fact, Field, Group, Info, Input, Language, Problem,
    Recognition, Report, Tone, Tool, Trigger, Wants,
};

use crate::bytes;
use method::Method;
use sums::Expected;

static INFO: Info = Info {
    id: "hash",
    name: "Hash",
    summary: "Calculate and check hashes of texts and files",
    group: Group::Security,
    keywords: &[
        "md5", "sha1", "sha256", "sha512", "sha3", "blake3", "crc32", "hmac", "checksum", "shasum",
    ],
    icon: "fingerprint-pattern",
    contacts: None,
};

const ONE: &str = "one";
const FILES: &str = "files";
const MODES: &[Choice] = &[Choice::new(ONE, "One value"), Choice::new(FILES, "Files")];

const ALGORITHMS: &[Choice] = &[
    choice(Method::Md5),
    choice(Method::Sha1),
    choice(Method::Sha256),
    choice(Method::Sha384),
    choice(Method::Sha512),
    choice(Method::Sha3_256),
    choice(Method::Sha3_512),
    choice(Method::Blake3),
    choice(Method::Crc32),
];

const fn choice(method: Method) -> Choice {
    Choice::new(method.id(), method.name())
}

const EXAMPLE: &str = "The quick brown fox jumps over the lazy dog";
/// The result of `shasum -a 256` for `EXAMPLE`.
const EXAMPLE_HASH: &str = "d7a8fbb307d7809469ca9abcb0082e4f8d5651e46d3cdb762d02d0bf37c9e592";

/// Calculates and compares hashes.
#[derive(Debug)]
pub struct Hash;

impl Tool for Hash {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn modes(&self) -> &'static [Choice] {
        MODES
    }

    fn fields(&self, input: &Input) -> Vec<Field> {
        if input.mode() == FILES {
            return vec![
                Field::paths("paths", "Files", Wants::Files),
                Field::choice("algorithm", "Algorithm", ALGORITHMS).preselect(Method::Sha256.id()),
                Field::content("checksums", "Checksum file", Language::Plain)
                    .hint("Paste the lines of shasum, sha256sum, b3sum, or openssl")
                    .optional(),
            ];
        }
        vec![
            Field::content("source", "Text or file", Language::Plain)
                .hint("Type a text, or drop a file"),
            Field::line("expected", "Expected hash")
                .hint("Paste a hash to compare it with the result")
                .optional(),
            Field::secret("secret", "HMAC key")
                .help("With a key, the result contains HMACs instead of hashes.")
                .optional(),
        ]
    }

    fn trigger(&self, input: &Input) -> Trigger {
        let is_file = matches!(input.content("source"), Content::File(_));
        if input.mode() == FILES || is_file {
            Trigger::Request { label: "Calculate" }
        } else {
            Trigger::Live
        }
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        if input.mode() == FILES {
            files::run(input, control)
        } else {
            run_one(input, control)
        }
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Text(text) = clip else {
            return None;
        };
        let text = text.trim();
        let methods = Method::with_digits(text.len());
        let is_hash = text.bytes().all(|byte| byte.is_ascii_hexdigit());
        // Eight digits are more often another number than a CRC32 value.
        if !is_hash || methods.is_empty() || methods == [Method::Crc32] {
            return None;
        }
        let description = format!("{} hash", method::list(&methods, "or"));
        let input = Input::new(ONE).with("expected", text);
        Some(Recognition::new(Confidence::Possible, description, input))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        // An example of the other mode would need files.
        (mode == ONE).then(|| {
            Input::new(mode)
                .with("source", EXAMPLE)
                .with("expected", EXAMPLE_HASH)
        })
    }
}

fn run_one(input: &Input, control: &Control) -> Result<Report, Problem> {
    let key = input.text("secret").as_bytes();
    let (methods, mut hashers): (Vec<_>, Vec<_>) = Method::ALL
        .into_iter()
        .filter_map(|method| Some((method, method.start(key)?)))
        .unzip();
    reader::feed(input.content("source"), &mut hashers, control)?;
    let hashes = hashers
        .into_iter()
        .map(|hasher| bytes::hex(&hasher.finish()));
    let hashes: Vec<_> = methods.into_iter().zip(hashes).collect();

    let mut report = Report::new();
    let (noun, prefix) = if key.is_empty() {
        ("hash", "")
    } else {
        ("HMAC", "HMAC-")
    };
    let expected = input.text("expected");
    if !expected.trim().is_empty() {
        let (tone, text) = compare(&Expected::read(expected), &hashes, noun);
        report = report.note(tone, text);
    }
    let facts = hashes.into_iter().map(|(method, hash)| {
        // The known attacks on MD5 and SHA-1 do not break an HMAC.
        let note = if key.is_empty() {
            method.weakness()
        } else {
            ""
        };
        Fact::new(format!("{prefix}{}", method.name()), hash).note(note)
    });
    let title = if key.is_empty() { "Hashes" } else { "HMACs" };
    Ok(report.facts(title, facts.collect()))
}

/// Returns the conclusion about an expected hash.
fn compare(expected: &Expected, hashes: &[(Method, String)], noun: &str) -> (Tone, String) {
    let (methods, expected) = match expected {
        Expected::Hash(methods, hash) => (methods, hash),
        Expected::WrongLength(digits) => {
            let text = format!(
                "The expected hash has {digits} digits. No method of the tool has a hash with that length."
            );
            return (Tone::Caution, text);
        }
        Expected::NoHash => {
            let text = "The expected hash contains other characters than hexadecimal digits.";
            return (Tone::Caution, text.to_owned());
        }
    };
    let possible = hashes.iter().filter(|(method, _)| methods.contains(method));
    let mut same = possible.clone().filter(|(_, hash)| hash == expected);
    if let Some((method, _)) = same.next() {
        return (
            Tone::Good,
            format!("The {} {noun} is correct.", method.name()),
        );
    }
    let methods: Vec<_> = possible.map(|(method, _)| *method).collect();
    if methods.is_empty() {
        let text = "The expected hash belongs to a method without an HMAC.";
        return (Tone::Caution, text.to_owned());
    }
    let ending = match (methods.len(), noun) {
        (1, _) => "",
        (_, "hash") => "es",
        _ => "s",
    };
    let names = method::list(&methods, "and");
    let text = format!("The expected hash is different from the {names} {noun}{ending}.");
    (Tone::Bad, text)
}
