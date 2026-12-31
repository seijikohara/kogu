//! The encoding of URLs with `%` and two hexadecimal digits.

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_escape_is_one_byte() {
        let decoded = decode("a%20b%2F%E5%80%a4", false);
        assert_eq!(decoded.bytes, "a b/値".as_bytes());
        assert_eq!(decoded.escapes, 5);
        assert!(decoded.strays.is_empty());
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
