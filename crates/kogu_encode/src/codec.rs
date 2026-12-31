//! Encodings that write bytes as text.
//!
//! The functions for the opposite direction are in the module, not in a crate. They
//! accept the spellings that occur in practice, and show the position of a wrong
//! character in the source.

use std::ops::Range;

use data_encoding::{
    BASE32, BASE32_NOPAD, BASE64, BASE64_NOPAD, BASE64URL, BASE64URL_NOPAD, HEXLOWER,
};
use kogu_tool::{Choice, Control, Problem, format, place};

use crate::kind;

/// The highest number of bytes for Base58. The time grows with the square of the length.
const BASE58_LIMIT: usize = 32_768;
const BASE58: &[u8; 58] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
/// A number of 32 bits contains five digits of Base58, and a product fits into 64 bits.
const BASE58_GROUP: usize = 5;
/// 58 to the power of [`BASE58_GROUP`].
const BASE58_GROUP_VALUE: u64 = 656_356_768;
/// The first character of Ascii85.
const ASCII85_START: u8 = b'!';
/// The tools ask for a cancellation after the number of bytes.
const CHECK_INTERVAL: usize = 1 << 20;
/// The value of a character that an alphabet does not use.
const UNUSED: u8 = u8::MAX;

/// An encoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alphabet {
    /// The standard alphabet of RFC 4648.
    Base64,
    /// The alphabet of RFC 4648 for URLs and file names.
    Base64Url,
    /// The alphabet of RFC 4648 with capital letters and digits.
    Base32,
    /// The alphabet of Bitcoin.
    Base58,
    /// The alphabet of Adobe.
    Ascii85,
    /// Two digits for each byte.
    Hex,
}

impl Alphabet {
    /// All encodings in the order of the choices.
    pub const ALL: [Self; 6] = [
        Self::Base64,
        Self::Base64Url,
        Self::Base32,
        Self::Base58,
        Self::Ascii85,
        Self::Hex,
    ];

    /// Returns the value for a field.
    pub const fn choice(self) -> Choice {
        match self {
            Self::Base64 => Choice::new("base64", "Base64"),
            Self::Base64Url => Choice::new("base64url", "Base64 for URLs"),
            Self::Base32 => Choice::new("base32", "Base32"),
            Self::Base58 => Choice::new("base58", "Base58"),
            Self::Ascii85 => Choice::new("ascii85", "Ascii85"),
            Self::Hex => Choice::new("hex", "Hexadecimal"),
        }
    }

    /// Returns the encoding of a selected choice.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|item| item.choice().id == id)
    }

    /// Returns whether the encoding fills the last group with `=`.
    pub const fn has_padding(self) -> bool {
        matches!(self, Self::Base64 | Self::Base64Url | Self::Base32)
    }

    /// Returns the name in a sentence.
    const fn name(self) -> &'static str {
        match self {
            Self::Base64 | Self::Base64Url => "Base64",
            Self::Base32 => "Base32",
            Self::Base58 => "Base58",
            Self::Ascii85 => "Ascii85",
            Self::Hex => "hexadecimal",
        }
    }
}

/// Writes bytes as text.
///
/// # Errors
///
/// Returns a problem for too many bytes, or if the user canceled the tool.
pub fn encode(
    bytes: &[u8],
    alphabet: Alphabet,
    has_padding: bool,
    control: &Control,
) -> Result<String, Problem> {
    control.check()?;
    Ok(match (alphabet, has_padding) {
        (Alphabet::Base64, true) => BASE64.encode(bytes),
        (Alphabet::Base64, false) => BASE64_NOPAD.encode(bytes),
        (Alphabet::Base64Url, true) => BASE64URL.encode(bytes),
        (Alphabet::Base64Url, false) => BASE64URL_NOPAD.encode(bytes),
        (Alphabet::Base32, true) => BASE32.encode(bytes),
        (Alphabet::Base32, false) => BASE32_NOPAD.encode(bytes),
        (Alphabet::Hex, _) => HEXLOWER.encode(bytes),
        (Alphabet::Ascii85, _) => encode_ascii85(bytes),
        (Alphabet::Base58, _) => encode_base58(bytes, control)?,
    })
}

/// Reads the bytes in a text.
///
/// The function accepts white space at all positions and missing `=` characters. Both
/// alphabets of Base64 are equal. Hexadecimal digits can have `:`, `-`, `,`, `0x`, and
/// `\x` between the bytes.
///
/// # Errors
///
/// Returns a problem with the position of the first wrong character.
pub fn decode(text: &str, alphabet: Alphabet, control: &Control) -> Result<Vec<u8>, Problem> {
    control.check()?;
    match alphabet {
        Alphabet::Base58 => decode_base58(text, control),
        Alphabet::Ascii85 => decode_ascii85(text, control),
        _ => decode_bits(text, alphabet, control),
    }
}

/// Returns the encoding of a text.
///
/// A short text often follows the rules of several encodings. The function prefers an
/// encoding with a readable text or a known type as the result. The order in the
/// function decides between equal ones: an encoding with fewer characters is first.
pub fn detect(text: &str, candidates: &[Alphabet]) -> Alphabet {
    const ORDER: [Alphabet; 5] = [
        Alphabet::Hex,
        Alphabet::Base32,
        Alphabet::Base64,
        Alphabet::Base58,
        Alphabet::Ascii85,
    ];
    /// The number of characters without white space that are sufficient. The number is a
    /// multiple of the group of each encoding.
    const SAMPLE: usize = 7_680;
    /// The separators of hexadecimal digits have no fixed distance. The start of a byte with
    /// `0x` has at most three characters.
    const INCOMPLETE_BYTE: usize = 3;
    if candidates.contains(&Alphabet::Ascii85) && text.trim_start().starts_with("<~") {
        return Alphabet::Ascii85;
    }
    // The ends of the lines would move the end of the sample into a group.
    let mut characters = text.chars().filter(|c| !c.is_ascii_whitespace());
    let sample: String = characters.by_ref().take(SAMPLE).collect();
    let sample = sample.as_str();
    let is_part = characters.next().is_some();
    let mut first = None;
    for alphabet in ORDER {
        if !candidates.contains(&alphabet) {
            continue;
        }
        // Capital letters are the usual form of Base32. All other texts are more often
        // Base64.
        if alphabet == Alphabet::Base32 && sample.bytes().any(|c| c.is_ascii_lowercase()) {
            continue;
        }
        let cuts = if is_part && alphabet == Alphabet::Hex {
            INCOMPLETE_BYTE
        } else {
            0
        };
        let bytes = (0..=cuts).find_map(|cut| {
            let part = &sample[..sample.floor_char_boundary(sample.len() - cut)];
            decode(part, alphabet, &Control::default()).ok()
        });
        let Some(bytes) = bytes else {
            continue;
        };
        // The alphabet for URLs differs only in two characters.
        let alphabet = match alphabet {
            Alphabet::Base64
                if candidates.contains(&Alphabet::Base64Url) && sample.contains(['-', '_']) =>
            {
                Alphabet::Base64Url
            }
            _ => alphabet,
        };
        if is_known(&bytes, is_part) {
            return alphabet;
        }
        // Most texts with punctuation marks follow the rules of Ascii85. An unknown result
        // therefore shows an error in another encoding.
        if alphabet != Alphabet::Ascii85 && !bytes.is_empty() {
            first.get_or_insert(alphabet);
        }
    }
    first.unwrap_or(Alphabet::Base64)
}

/// Returns whether bytes are a readable text or have a known signature. The last
/// character of the text can be incomplete if the bytes are only a part.
pub fn is_known(bytes: &[u8], is_part: bool) -> bool {
    /// A character of UTF-8 has at most four bytes, so three can be at the end.
    const INCOMPLETE: usize = 3;
    if bytes.is_empty() {
        return false;
    }
    let ends = if is_part { INCOMPLETE } else { 0 };
    let is_text = (0..=ends.min(bytes.len() - 1))
        .any(|cut| kind::readable(&bytes[..bytes.len() - cut]).is_some());
    is_text || kind::from_signature(bytes).is_some()
}

/// Creates the problem for a character that the encoding does not use.
fn wrong_character(text: &str, offset: usize, alphabet: Alphabet) -> Problem {
    let range = place::character(text, offset);
    let name = alphabet.name();
    let mut start = name.to_owned();
    start[..1].make_ascii_uppercase();
    let character = &text[range.clone()];
    let message = match alphabet {
        Alphabet::Hex => format!("\"{character}\" is not a hexadecimal digit."),
        _ if character == "=" => format!("{start} uses the character \"=\" only at the end."),
        _ => format!("{start} does not use the character \"{character}\"."),
    };
    Problem::new(message)
        .hint("Remove the character, or select another encoding.")
        .in_field("source")
        .at(range)
}

/// Creates the problem for a text with an incomplete last byte.
fn incomplete(range: Range<usize>, alphabet: Alphabet) -> Problem {
    let name = alphabet.name();
    Problem::new(format!(
        "The {name} text ends before its last byte is complete."
    ))
    .hint("Copy the complete text, or select another encoding.")
    .in_field("source")
    .at(range)
}

/// Reads an encoding in which each character has a fixed number of bits.
fn decode_bits(text: &str, alphabet: Alphabet, control: &Control) -> Result<Vec<u8>, Problem> {
    let (width, values) = match alphabet {
        Alphabet::Hex => (4, values(b"0123456789abcdef", b"0123456789ABCDEF")),
        Alphabet::Base32 => (
            5,
            values(
                b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567",
                b"abcdefghijklmnopqrstuvwxyz234567",
            ),
        ),
        _ => (
            6,
            values(
                b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/",
                b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_",
            ),
        ),
    };
    let is_hex = alphabet == Alphabet::Hex;
    let content = if is_hex {
        text
    } else {
        text.trim_end_matches(|c: char| c == '=' || c.is_ascii_whitespace())
    };
    let source = content.as_bytes();
    let mut bytes = Vec::with_capacity(source.len() / 8 * width + width);
    let (mut buffer, mut bits, mut last, mut index) = (0_u32, 0, 0, 0);
    while let Some(byte) = source.get(index) {
        if index % CHECK_INTERVAL == 0 {
            control.check()?;
        }
        if byte.is_ascii_whitespace() {
            index += 1;
            continue;
        }
        if is_hex && bits == 0 {
            if matches!(byte, b':' | b'-' | b',') {
                index += 1;
                continue;
            }
            if matches!(source.get(index..index + 2), Some(b"0x" | b"0X" | b"\\x")) {
                index += 2;
                continue;
            }
        }
        let value = values[usize::from(*byte)];
        if value == UNUSED {
            return Err(wrong_character(text, index, alphabet));
        }
        buffer = (buffer << width) | u32::from(value);
        bits += width;
        if bits >= 8 {
            bits -= 8;
            bytes.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
        last = index;
        index += 1;
    }
    // A complete character without a use shows that the text is too short.
    if bits >= width {
        return Err(incomplete(last..last + 1, alphabet));
    }
    Ok(bytes)
}

/// Returns the value of each byte. Both alphabets have the same values.
fn values(first: &[u8], second: &[u8]) -> [u8; 256] {
    let mut values = [UNUSED; 256];
    for alphabet in [first, second] {
        for (value, byte) in (0..).zip(alphabet) {
            values[usize::from(*byte)] = value;
        }
    }
    values
}

fn encode_ascii85(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() / 4 * 5 + 5);
    for group in bytes.chunks(4) {
        let mut filled = [0; 4];
        filled[..group.len()].copy_from_slice(group);
        let mut number = u32::from_be_bytes(filled);
        if number == 0 && group.len() == 4 {
            text.push('z');
            continue;
        }
        let mut digits = [0; 5];
        for digit in digits.iter_mut().rev() {
            *digit = (number % 85) as u8 + ASCII85_START;
            number /= 85;
        }
        text.extend(digits[..=group.len()].iter().copied().map(char::from));
    }
    text
}

fn decode_ascii85(text: &str, control: &Control) -> Result<Vec<u8>, Problem> {
    let mut content = text.trim_end();
    content = content.strip_suffix("~>").unwrap_or(content);
    let start = text.len() - text.trim_start().len();
    let start = if text[start..].starts_with("<~") {
        start + 2
    } else {
        start
    };
    let mut bytes = Vec::with_capacity(content.len() / 5 * 4 + 4);
    let mut group = Vec::with_capacity(5);
    let mut first = start;
    let mut last = start;
    for (index, byte) in content.bytes().enumerate().skip(start) {
        if index % CHECK_INTERVAL == 0 {
            control.check()?;
        }
        match byte {
            _ if byte.is_ascii_whitespace() => continue,
            b'z' if group.is_empty() => {
                bytes.extend([0; 4]);
                continue;
            }
            b'!'..=b'u' => {}
            _ => return Err(wrong_character(text, index, Alphabet::Ascii85)),
        }
        if group.is_empty() {
            first = index;
        }
        last = index;
        group.push(byte - ASCII85_START);
        if group.len() == 5 {
            push_ascii85(&group, first..last + 1, &mut bytes)?;
            group.clear();
        }
    }
    match group.len() {
        0 => {}
        1 => return Err(incomplete(last..last + 1, Alphabet::Ascii85)),
        length => {
            // The highest digit fills the group, so the first bytes are correct.
            group.resize(5, 84);
            push_ascii85(&group, first..last + 1, &mut bytes)?;
            bytes.truncate(bytes.len() + length - 5);
        }
    }
    Ok(bytes)
}

fn push_ascii85(group: &[u8], range: Range<usize>, bytes: &mut Vec<u8>) -> Result<(), Problem> {
    let number = group
        .iter()
        .fold(0_u64, |number, digit| number * 85 + u64::from(*digit));
    let number = u32::try_from(number).map_err(|_| {
        Problem::new("The group is larger than four bytes, so the text is not Ascii85.")
            .hint("Select another encoding.")
            .in_field("source")
            .at(range)
    })?;
    bytes.extend(number.to_be_bytes());
    Ok(())
}

/// Creates the problem for a value that is too long for Base58.
fn long_base58() -> Problem {
    Problem::new(format!(
        "Base58 is too slow for more than {}.",
        format::bytes(BASE58_LIMIT as u64)
    ))
    .hint("Select Base64 for long values.")
    .in_field("source")
}

fn encode_base58(bytes: &[u8], control: &Control) -> Result<String, Problem> {
    if bytes.len() > BASE58_LIMIT {
        return Err(long_base58());
    }
    let zeros = bytes.iter().take_while(|byte| **byte == 0).count();
    // The groups of digits, from the lowest to the highest one.
    let mut groups: Vec<u32> = Vec::new();
    for chunk in bytes[zeros..].chunks(4) {
        control.check()?;
        let shift = 8 * chunk.len();
        let start = chunk
            .iter()
            .fold(0, |value, byte| value << 8 | u64::from(*byte));
        multiply(&mut groups, 1 << shift, start, BASE58_GROUP_VALUE);
    }
    let mut digits = Vec::with_capacity(groups.len() * BASE58_GROUP);
    for mut group in groups {
        for _ in 0..BASE58_GROUP {
            digits.push(BASE58[(group % 58) as usize]);
            group /= 58;
        }
    }
    while digits.last() == Some(&BASE58[0]) {
        digits.pop();
    }
    digits.resize(digits.len() + zeros, BASE58[0]);
    Ok(digits.into_iter().rev().map(char::from).collect())
}

fn decode_base58(text: &str, control: &Control) -> Result<Vec<u8>, Problem> {
    let values = values(BASE58, BASE58);
    let mut digits = Vec::new();
    for (index, byte) in text.bytes().enumerate() {
        if byte.is_ascii_whitespace() {
            continue;
        }
        let value = values[usize::from(byte)];
        if value == UNUSED {
            return Err(wrong_character(text, index, Alphabet::Base58));
        }
        // A byte needs 1.37 digits.
        if digits.len() >= BASE58_LIMIT / 5 * 7 {
            return Err(long_base58());
        }
        digits.push(value);
    }
    let zeros = digits.iter().take_while(|digit| **digit == 0).count();
    let mut words: Vec<u32> = Vec::new();
    for chunk in digits[zeros..].chunks(BASE58_GROUP) {
        control.check()?;
        let start = chunk
            .iter()
            .fold(0, |value, digit| value * 58 + u64::from(*digit));
        let factor = chunk.iter().fold(1, |factor, _| factor * 58);
        multiply(&mut words, factor, start, 1 << 32);
    }
    let mut bytes: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    while bytes.last() == Some(&0) {
        bytes.pop();
    }
    bytes.resize(bytes.len() + zeros, 0);
    bytes.reverse();
    Ok(bytes)
}

/// Multiplies a large number by a factor and adds a value. The digits of the number are
/// below `base`, and the lowest digit is first. `base` and `factor` are at most 2 to the
/// power of 32, so each step fits into 64 bits.
fn multiply(digits: &mut Vec<u32>, factor: u64, value: u64, base: u64) {
    let mut carry = value;
    for digit in digits.iter_mut() {
        let product = u64::from(*digit) * factor + carry;
        *digit = (product % base) as u32;
        carry = product / base;
    }
    while carry > 0 {
        digits.push((carry % base) as u32);
        carry /= base;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "Kogu は道具箱です 🧰\n";

    fn encoded(bytes: &[u8], alphabet: Alphabet) -> String {
        encode(bytes, alphabet, true, &Control::default()).unwrap()
    }

    fn decoded(text: &str, alphabet: Alphabet) -> Vec<u8> {
        decode(text, alphabet, &Control::default()).unwrap()
    }

    fn problem(text: &str, alphabet: Alphabet) -> (String, Option<Range<usize>>) {
        let problem = decode(text, alphabet, &Control::default()).unwrap_err();
        assert_eq!(problem.field, Some("source"));
        (problem.message, problem.place)
    }

    /// The values are the output of `base64` in Python 3.15 and of a Base58 function
    /// with the integers of Python.
    const EXPECTED: [(Alphabet, &str); 6] = [
        (Alphabet::Base64, "S29ndSDjga/pgZPlhbfnrrHjgafjgZkg8J+nsAo="),
        (
            Alphabet::Base64Url,
            "S29ndSDjga_pgZPlhbfnrrHjgafjgZkg8J-nsAo=",
        ),
        (
            Alphabet::Base32,
            "JNXWO5JA4OA272MBSPSYLN7HV2Y6HANH4OAZSIHQT6T3ACQ=",
        ),
        (Alphabet::Base58, "4Rd8CAMhB5Zx3QuLeZqwSDHH2LRWY8aBaSCfFyNy"),
        (Alphabet::Ascii85, "95eHc+QJ$Vl%,&[Kt$6JZ/^D5j+3U@n=QV_$3"),
        (
            Alphabet::Hex,
            "4b6f677520e381afe98193e585b7e7aeb1e381a7e3819920f09fa7b00a",
        ),
    ];

    #[test]
    fn a_text_has_the_values_of_python() {
        for (alphabet, expected) in EXPECTED {
            assert_eq!(encoded(TEXT.as_bytes(), alphabet), expected);
            assert_eq!(decoded(expected, alphabet), TEXT.as_bytes(), "{alphabet:?}");
        }
    }

    #[test]
    fn the_test_values_of_rfc_4648_are_correct() {
        let words: [&[u8]; 7] = [b"", b"f", b"fo", b"foo", b"foob", b"fooba", b"foobar"];
        let base64 = [
            "", "Zg==", "Zm8=", "Zm9v", "Zm9vYg==", "Zm9vYmE=", "Zm9vYmFy",
        ];
        let base32 = [
            "",
            "MY======",
            "MZXQ====",
            "MZXW6===",
            "MZXW6YQ=",
            "MZXW6YTB",
            "MZXW6YTBOI======",
        ];
        for ((word, base64), base32) in words.into_iter().zip(base64).zip(base32) {
            assert_eq!(encoded(word, Alphabet::Base64), base64);
            assert_eq!(encoded(word, Alphabet::Base32), base32);
            assert_eq!(decoded(base64, Alphabet::Base64), word);
            assert_eq!(decoded(base32, Alphabet::Base32), word);
        }
        let control = Control::default();
        assert_eq!(
            encode(b"f", Alphabet::Base64Url, false, &control).unwrap(),
            "Zg"
        );
        assert_eq!(
            encode(b"f", Alphabet::Base32, false, &control).unwrap(),
            "MY"
        );
    }

    #[test]
    fn bytes_stay_equal_after_both_directions() {
        for length in [0, 1, 2, 3, 4, 5, 7, 8, 9, 255, 256, 1000] {
            let bytes: Vec<u8> = (0..length).map(|index| (index % 256) as u8).collect();
            let zeros = vec![0; length];
            for alphabet in Alphabet::ALL {
                assert_eq!(decoded(&encoded(&bytes, alphabet), alphabet), bytes);
                assert_eq!(decoded(&encoded(&zeros, alphabet), alphabet), zeros);
            }
        }
    }

    #[test]
    fn zeros_have_short_forms() {
        // The values are the output of Python 3.15.
        assert_eq!(encoded(b"\0\0\0\0ab", Alphabet::Base58), "11118Qq");
        assert_eq!(encoded(b"\0\0\x01", Alphabet::Base58), "112");
        assert_eq!(encoded(b"\0\0\0\0ab", Alphabet::Ascii85), "z@:B");
        assert_eq!(encoded(b"\0\0\x01", Alphabet::Ascii85), "!!!$");
        assert_eq!(encoded(b"\xff\xff\xff\xff", Alphabet::Ascii85), "s8W-!");
        // The value is in the draft of the IETF for Base58.
        assert_eq!(
            encoded(b"Hello World!", Alphabet::Base58),
            "2NEpo7TZRRrLZSi2U"
        );
    }

    #[test]
    fn other_spellings_are_correct() {
        assert_eq!(decoded(" Zm9\r\n v Yg", Alphabet::Base64), b"foob");
        assert_eq!(
            decoded("__-_", Alphabet::Base64),
            decoded("//+/", Alphabet::Base64Url)
        );
        assert_eq!(decoded("mzxw6", Alphabet::Base32), b"foo");
        assert_eq!(decoded("0x4B:6f-67 75", Alphabet::Hex), b"Kogu");
        assert_eq!(decoded("0x4b, 0x6f", Alphabet::Hex), b"Ko");
        assert_eq!(decoded("\\x4b\\x6F", Alphabet::Hex), b"Ko");
        assert_eq!(
            decoded("<~87cURD]i,\"Ebo80~>", Alphabet::Ascii85),
            b"Hello World!"
        );
        assert_eq!(
            decoded("87cUR D]i,\"\nEbo80", Alphabet::Ascii85),
            b"Hello World!"
        );
    }

    #[test]
    fn a_wrong_character_has_a_position() {
        assert_eq!(
            problem("Zm9v\nZm!v", Alphabet::Base64),
            (
                "Base64 does not use the character \"!\".".to_owned(),
                Some(7..8)
            )
        );
        assert_eq!(problem("Zm9v値", Alphabet::Base64).1, Some(4..7));
        assert_eq!(problem("Zg==Zg==", Alphabet::Base64).1, Some(2..3));
        assert_eq!(problem("MZXW1", Alphabet::Base32).1, Some(4..5));
        assert_eq!(
            problem("2NEpo0", Alphabet::Base58),
            (
                "Base58 does not use the character \"0\".".to_owned(),
                Some(5..6)
            )
        );
        assert_eq!(problem("4b6g", Alphabet::Hex).1, Some(3..4));
        assert_eq!(problem("87cUv", Alphabet::Ascii85).1, Some(4..5));
        assert_eq!(problem("87z", Alphabet::Ascii85).1, Some(2..3));
    }

    #[test]
    fn a_wrong_length_is_a_problem() {
        let one = "The Base64 text ends before its last byte is complete.";
        assert_eq!(
            problem("Zm9vY", Alphabet::Base64),
            (one.to_owned(), Some(4..5))
        );
        assert_eq!(problem("Zm9vY==\n", Alphabet::Base64).1, Some(4..5));
        assert_eq!(problem("MZXW6YTBO", Alphabet::Base32).1, Some(8..9));
        assert_eq!(problem("MZX", Alphabet::Base32).1, Some(2..3));
        assert_eq!(problem("4b6", Alphabet::Hex).1, Some(2..3));
        assert_eq!(problem("87cUR8", Alphabet::Ascii85).1, Some(5..6));
        // The group is larger than four bytes.
        assert_eq!(problem("s8W-\"", Alphabet::Ascii85).1, Some(0..5));
    }

    #[test]
    fn a_long_base58_text_is_a_problem() {
        let control = Control::default();
        let bytes = vec![1; BASE58_LIMIT + 1];
        assert!(encode(&bytes, Alphabet::Base58, true, &control).is_err());
        let text = "2".repeat(BASE58_LIMIT * 2);
        assert!(decode(&text, Alphabet::Base58, &control).is_err());
        let bytes: Vec<u8> = (0..5000_usize).map(|i| (i * 7 + i / 251) as u8).collect();
        let text = encoded(&bytes, Alphabet::Base58);
        // The length is from Python 3.15.
        assert_eq!(text.len(), 6828);
        assert_eq!(decoded(&text, Alphabet::Base58), bytes);
    }

    #[test]
    fn the_tool_detects_the_alphabet() {
        for (alphabet, text) in EXPECTED {
            assert_eq!(detect(text, &Alphabet::ALL), alphabet, "{text}");
        }
        assert_eq!(detect("<~z~>", &Alphabet::ALL), Alphabet::Ascii85);
        assert_eq!(detect("SGVsbG8", &Alphabet::ALL), Alphabet::Base64);
        assert_eq!(detect("deadbeef", &Alphabet::ALL), Alphabet::Hex);
        assert_eq!(
            detect("4bZ", &[Alphabet::Hex, Alphabet::Base64]),
            Alphabet::Base64
        );
        assert_eq!(detect("!", &Alphabet::ALL), Alphabet::Base64);
        assert_eq!(detect("Zm9v!Zg==", &Alphabet::ALL), Alphabet::Base64);
        assert_eq!(detect("Zm9!Zm9v", &Alphabet::ALL), Alphabet::Base64);
        assert_eq!(detect("", &Alphabet::ALL), Alphabet::Base64);
    }

    #[test]
    fn the_tool_detects_long_hexadecimal_text_with_separators() {
        /// Writes digits in groups with a text after each group and after each line.
        fn grouped(digits: &str, group: usize, line: usize, texts: [&str; 2]) -> String {
            let mut text = String::new();
            for (index, digit) in digits.chars().enumerate() {
                if index > 0 && index % line == 0 {
                    text.push_str(texts[1]);
                } else if index > 0 && index % group == 0 {
                    text.push_str(texts[0]);
                }
                text.push(digit);
            }
            text
        }
        let bytes: Vec<u8> = (0..6008_usize).map(|i| (i * 7 + i / 251) as u8).collect();
        let digits = encoded(&bytes, Alphabet::Hex);
        // `xxd -p` writes 60 digits in a line, `xxd` separates four digits, and
        // `openssl x509 -text` writes colons.
        for (group, line, texts) in [
            (60, 60, ["", "\n"]),
            (60, 60, ["", "\r\n"]),
            (2, 32, [" ", "\n"]),
            (4, 32, [" ", "\n"]),
            (2, 30, [":", ":\n    "]),
            (8, 32, ["-", ", "]),
            (2, 32, [", 0x", ",\n0x"]),
        ] {
            // Each start moves the end of the examined part.
            for start in 0..12 {
                let text = grouped(&digits[start * 2..], group, line, texts);
                let text = format!("{}{text}", " ".repeat(start));
                assert_eq!(detect(&text, &Alphabet::ALL), Alphabet::Hex, "{texts:?}");
                assert_eq!(decoded(&text, Alphabet::Hex), bytes[start..]);
            }
        }
        // `base64` writes 76 characters in a line.
        let text = grouped(&encoded(&bytes, Alphabet::Base64), 76, 76, ["", "\n"]);
        assert_eq!(detect(&text, &Alphabet::ALL), Alphabet::Base64);
    }

    #[test]
    fn a_canceled_tool_stops() {
        let control = Control::default();
        control.cancel();
        let problem = encode(&[1; 5000], Alphabet::Base58, true, &control).unwrap_err();
        assert!(problem.is_canceled());
    }
}
