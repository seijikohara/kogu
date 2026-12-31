//! Texts in a file.

use std::{
    fs::File,
    io::{self, Read as _},
};

use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE};
use kogu_tool::Control;

/// The shortest text that the tool shows, in characters. The program `strings` has the
/// same limit.
const SHORTEST: usize = 4;
/// The longest text that the tool shows as one string, in characters.
const LONGEST: usize = 10_000;
/// The number of bytes that the tool reads at once.
const BLOCK: usize = 1 << 20;

/// The encoding and the line ends of a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Description {
    /// The name of the encoding.
    pub encoding: String,
    /// The characters at the end of the lines.
    pub ends: String,
}

/// Describes a text from its first bytes, or returns `None` for other data. The option
/// `is_complete` tells whether the bytes contain the complete file.
pub fn describe(head: &[u8], is_complete: bool) -> Option<Description> {
    if head.is_empty() {
        return None;
    }
    let (encoding, mark) =
        Encoding::for_bom(head).map_or((None, 0), |(encoding, mark)| (Some(encoding), mark));
    let body = &head[mark..];
    let (name, text) = if let Some(encoding) = encoding {
        let text = if encoding == UTF_8 {
            utf8(body, is_complete)?
        } else {
            decode(encoding, body, is_complete)?
        };
        (format!("{} with BOM", encoding.name()), text)
    } else if let Some(text) = utf8(body, is_complete) {
        let is_ascii = text.is_ascii();
        (if is_ascii { "ASCII" } else { "UTF-8" }.to_owned(), text)
    } else {
        let encoding = guess(body)?;
        (
            encoding.name().to_owned(),
            decode(encoding, body, is_complete)?,
        )
    };
    text.chars().all(is_text).then(|| Description {
        encoding: name,
        ends: ends(&text),
    })
}

/// Returns the text without an incomplete character at its end.
fn utf8(bytes: &[u8], is_complete: bool) -> Option<String> {
    let text = match std::str::from_utf8(bytes) {
        Ok(text) => text,
        Err(error) if error.error_len().is_none() && !is_complete => {
            std::str::from_utf8(&bytes[..error.valid_up_to()]).ok()?
        }
        Err(_) => return None,
    };
    Some(text.to_owned())
}

fn decode(encoding: &'static Encoding, bytes: &[u8], is_complete: bool) -> Option<String> {
    let mut decoder = encoding.new_decoder_without_bom_handling();
    let mut text = String::with_capacity(decoder.max_utf8_buffer_length(bytes.len())?);
    let (_, _, has_errors) = decoder.decode_to_string(bytes, &mut text, is_complete);
    (!has_errors).then_some(text)
}

/// Returns the encoding of a text without a mark.
fn guess(bytes: &[u8]) -> Option<&'static Encoding> {
    if bytes.contains(&0) {
        // In UTF-16, one byte of each ASCII character is zero.
        let zeros = |first: usize| {
            let bytes = bytes.iter().skip(first).step_by(2);
            bytes.filter(|byte| **byte == 0).count()
        };
        let half = bytes.len() / 2;
        return match (zeros(0), zeros(1)) {
            (even, odd) if odd > half / 2 && even < half / 20 + 1 => Some(UTF_16LE),
            (even, odd) if even > half / 2 && odd < half / 20 + 1 => Some(UTF_16BE),
            _ => None,
        };
    }
    let mut detector = EncodingDetector::new(Iso2022JpDetection::Allow);
    detector.feed(bytes, true);
    Some(detector.guess(None, Utf8Detection::Deny))
}

/// Returns whether a character is usual in a text file.
fn is_text(character: char) -> bool {
    !character.is_control() || matches!(character, '\t' | '\n' | '\r' | '\u{c}' | '\u{1b}')
}

fn ends(text: &str) -> String {
    let crlf = text.matches("\r\n").count();
    let lf = text.matches('\n').count() - crlf;
    let cr = text.matches('\r').count() - crlf;
    let counts = [(lf, "LF"), (crlf, "CRLF"), (cr, "CR")];
    let present: Vec<_> = counts.into_iter().filter(|(count, _)| *count > 0).collect();
    match present.as_slice() {
        [] => "One line".to_owned(),
        [(_, "LF")] => "LF (macOS, Linux)".to_owned(),
        [(_, "CRLF")] => "CRLF (Windows)".to_owned(),
        [_] => "CR (old Mac)".to_owned(),
        _ => {
            let counts = present
                .iter()
                .map(|(count, name)| format!("{count} {name}"));
            format!("Mixed: {}", counts.collect::<Vec<_>>().join(", "))
        }
    }
}

/// The readable texts in binary data.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Strings {
    /// The texts in the order of the file.
    pub texts: Vec<String>,
    /// Whether the file can contain more texts.
    pub is_incomplete: bool,
}

/// Returns the first `limit` texts in the first `length` bytes of a file.
pub fn strings(file: &File, limit: usize, length: u64, control: &Control) -> io::Result<Strings> {
    let mut found = Finder {
        limit,
        ..Finder::default()
    };
    let is_longer = file.metadata()?.len() > length;
    let mut file = file.take(length);
    let mut buffer = Vec::with_capacity(BLOCK + 4);
    loop {
        if control.is_canceled() {
            return Err(io::Error::other("The user canceled the tool"));
        }
        let read = file.by_ref().take(BLOCK as u64).read_to_end(&mut buffer)?;
        let used = found.add(&buffer, read == 0);
        buffer.drain(..used);
        if read == 0 || found.is_full() {
            break;
        }
    }
    found.finish();
    let is_incomplete = is_longer || found.is_full();
    found.texts.truncate(limit);
    Ok(Strings {
        texts: found.texts,
        is_incomplete,
    })
}

#[derive(Default)]
struct Finder {
    limit: usize,
    texts: Vec<String>,
    present: String,
    characters: usize,
}

impl Finder {
    fn is_full(&self) -> bool {
        self.texts.len() > self.limit
    }

    /// Adds bytes, and returns the number of used ones. An incomplete character at the
    /// end stays for the next call.
    fn add(&mut self, bytes: &[u8], is_last: bool) -> usize {
        let mut used = 0;
        for chunk in bytes.utf8_chunks() {
            for character in chunk.valid().chars() {
                if is_readable(character) && self.characters < LONGEST {
                    self.present.push(character);
                    self.characters += 1;
                } else {
                    self.finish();
                    if self.is_full() {
                        return bytes.len();
                    }
                }
            }
            used += chunk.valid().len();
            let invalid = chunk.invalid();
            let is_incomplete =
                std::str::from_utf8(invalid).is_err_and(|error| error.error_len().is_none());
            if !invalid.is_empty()
                && is_incomplete
                && !is_last
                && used + invalid.len() == bytes.len()
            {
                return used;
            }
            if !invalid.is_empty() {
                self.finish();
            }
            used += invalid.len();
        }
        used
    }

    fn finish(&mut self) {
        let text = std::mem::take(&mut self.present);
        if self.characters >= SHORTEST {
            self.texts.push(text);
        }
        self.characters = 0;
    }
}

/// Returns whether a character is a part of a readable text. Random bytes often are a
/// rare UTF-8 character, so only letters and digits count outside ASCII.
fn is_readable(character: char) -> bool {
    if character.is_ascii() {
        character.is_ascii_graphic() || matches!(character, ' ' | '\t')
    } else {
        character.is_alphanumeric()
    }
}
