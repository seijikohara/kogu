//! The encoding of URLs with `%` and two hexadecimal digits.

use std::{fmt::Write as _, ops::Range};

/// The bytes of a decoded text.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Decoded {
    /// The bytes.
    pub bytes: Vec<u8>,
    /// The positions in the source for each `%` without two hexadecimal digits. The
    /// bytes contain the `%` itself.
    pub strays: Vec<usize>,
    /// The number of bytes that had an escape in the source.
    pub escapes: usize,
}

/// Returns the byte of the escape at a position.
pub fn escape_at(bytes: &[u8], index: usize) -> Option<u8> {
    let digit = |offset| {
        let byte = *bytes.get(index + offset)?;
        char::from(byte).to_digit(16)
    };
    if bytes.get(index) != Some(&b'%') {
        return None;
    }
    u8::try_from(digit(1)? * 16 + digit(2)?).ok()
}

/// Decodes a text. A form uses `+` for a space.
pub fn decode(text: &str, plus_is_space: bool) -> Decoded {
    let source = text.as_bytes();
    let mut decoded = Decoded::default();
    let mut index = 0;
    while let Some(byte) = source.get(index) {
        if let Some(byte) = escape_at(source, index) {
            decoded.bytes.push(byte);
            decoded.escapes += 1;
            index += 3;
            continue;
        }
        match byte {
            b'%' => {
                decoded.strays.push(index);
                decoded.bytes.push(b'%');
            }
            b'+' if plus_is_space => decoded.bytes.push(b' '),
            _ => decoded.bytes.push(*byte),
        }
        index += 1;
    }
    decoded
}

/// Returns the bytes of the source that became the decoded byte at a position.
pub fn source_range(text: &str, position: usize) -> Range<usize> {
    let source = text.as_bytes();
    let length = |index| {
        if escape_at(source, index).is_some() {
            3
        } else {
            1
        }
    };
    let mut index = 0;
    for _ in 0..position {
        index += length(index);
    }
    index.min(source.len())..(index + length(index)).min(source.len())
}

/// Encodes all bytes of a text for which `is_kept` is false. The present escapes can stay.
pub fn encode(text: &str, keeps_escapes: bool, is_kept: impl Fn(u8) -> bool) -> String {
    let mut encoded = String::with_capacity(text.len());
    let mut kept_until = 0;
    for (index, byte) in text.bytes().enumerate() {
        if keeps_escapes && escape_at(text.as_bytes(), index).is_some() {
            kept_until = index + 3;
        }
        if index < kept_until || (byte.is_ascii() && is_kept(byte)) {
            encoded.push(char::from(byte));
        } else {
            // A string accepts all text, so the result has no error.
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_stays_equal_after_both_directions() {
        // The value is the output of `urllib.parse.quote` in Python 3.15.
        let encoded = encode("a b/値", false, |byte| byte.is_ascii_alphanumeric());
        assert_eq!(encoded, "a%20b%2F%E5%80%A4");
        let decoded = decode(&encoded, false);
        assert_eq!(decoded.bytes, "a b/値".as_bytes());
        assert_eq!(decoded.escapes, 5);
        assert!(decoded.strays.is_empty());
    }

    #[test]
    fn a_decoded_byte_has_a_position_in_the_source() {
        assert_eq!(source_range("a%20b", 0), 0..1);
        assert_eq!(source_range("a%20b", 1), 1..4);
        assert_eq!(source_range("a%20b", 2), 4..5);
        assert_eq!(source_range("a%20b", 9), 5..5);
        assert_eq!(encode("%41%4", true, |_| false), "%41%25%34");
    }

    #[test]
    fn a_stray_percent_sign_stays() {
        let decoded = decode("100% %4 %zz%41+", true);
        assert_eq!(decoded.bytes, b"100% %4 %zzA ");
        assert_eq!(decoded.strays, [3, 5, 8]);
        assert_eq!(decode("%", false).strays, [0]);
        assert_eq!(decode("%値", false).bytes, "%値".as_bytes());
        assert_eq!(decode("+", false).bytes, b"+");
    }
}
