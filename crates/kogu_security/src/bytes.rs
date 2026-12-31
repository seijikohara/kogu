//! Texts for bytes.

use data_encoding::{BASE64_NOPAD, BASE64URL_NOPAD, HEXLOWER, HEXLOWER_PERMISSIVE, HEXUPPER};

/// Returns lowercase hexadecimal digits.
pub fn hex(bytes: &[u8]) -> String {
    HEXLOWER.encode(bytes)
}

/// Returns uppercase hexadecimal digits with a colon between two bytes, as `openssl` does.
pub fn hex_with_colons(bytes: &[u8]) -> String {
    let parts: Vec<_> = bytes.iter().map(|byte| HEXUPPER.encode(&[*byte])).collect();
    parts.join(":")
}

/// Reads hexadecimal digits in both cases. Spaces and colons have no effect.
pub fn from_hex(text: &str) -> Option<Vec<u8>> {
    let is_digit = |byte: &u8| !byte.is_ascii_whitespace() && *byte != b':';
    let digits: Vec<_> = text.bytes().filter(is_digit).collect();
    HEXLOWER_PERMISSIVE.decode(&digits).ok()
}

/// Reads Base64 with the alphabet of MIME. Spaces and the padding have no effect.
pub fn from_base64(text: &str) -> Option<Vec<u8>> {
    BASE64_NOPAD.decode(&base64_digits(text)).ok()
}

/// Reads Base64 with the alphabet for URLs. Spaces and the padding have no effect.
pub fn from_base64url(text: &str) -> Option<Vec<u8>> {
    BASE64URL_NOPAD.decode(&base64_digits(text)).ok()
}

/// Returns the characters of a Base64 text without the spaces and the padding.
fn base64_digits(text: &str) -> Vec<u8> {
    let text = text.trim_ascii_end().trim_end_matches('=');
    text.bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_have_a_text_in_both_directions() {
        assert_eq!(hex(&[0, 0xAB]), "00ab");
        assert_eq!(hex_with_colons(&[0, 0xAB]), "00:AB");
        assert_eq!(hex_with_colons(&[]), "");
        assert_eq!(from_hex("00:Ab c1\n"), Some(vec![0, 0xAB, 0xC1]));
        assert_eq!(from_hex("abc"), None);
        assert_eq!(from_hex("値"), None);
        // `printf '\xfb\xff' | base64` prints `+/8=`.
        assert_eq!(from_base64("+/\n8= "), Some(vec![0xFB, 0xFF]));
        assert_eq!(from_base64("-_8"), None);
        assert_eq!(from_base64url("-_8="), Some(vec![0xFB, 0xFF]));
        assert_eq!(from_base64url("a"), None);
        assert_eq!(from_base64(""), Some(Vec::new()));
    }
}
