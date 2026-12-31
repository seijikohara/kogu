//! Texts that a program read with a wrong encoding.

use encoding_rs::{Encoding, SHIFT_JIS, UTF_8, WINDOWS_1252};
use kogu_tool::{Control, Problem};

use super::charset;

/// The longest text that the tool examines, in bytes.
const TEXT_LIMIT: usize = 1_000_000;
/// The start of a long text shows whether the text has the mistake. The search for the
/// characters of Shift_JIS needs much time.
const START: usize = 4_096;
/// The fewest correct characters in a restored text with gaps.
const CORRECT_COUNT: usize = 2;
/// The part of the bytes that must be correct in a restored text with gaps: one of the
/// number. Shift_JIS often loses two of three characters.
const CORRECT_PART: usize = 4;

/// A text with its characters before the mistake.
#[derive(Debug, PartialEq, Eq)]
pub struct Original {
    /// The text. U+FFFD is at the place of each gap.
    pub text: String,
    /// The number of the gaps.
    pub gaps: usize,
    /// The encoding that the program used instead of UTF-8.
    pub wrong: &'static Encoding,
}

/// Restores a text in UTF-8 that a program read as Windows-1252 or as Shift_JIS. The
/// function returns `None` for a usual text.
///
/// # Errors
///
/// Returns a problem if the user canceled the tool.
pub fn restore(text: &str, control: &Control) -> Result<Option<Original>, Problem> {
    if text.is_ascii() || text.len() > TEXT_LIMIT {
        return Ok(None);
    }
    for wrong in [WINDOWS_1252, SHIFT_JIS] {
        let start = &text[..text.floor_char_boundary(START)];
        let is_part = start.len() < text.len();
        if is_part && !start.is_ascii() && restore_from(start, wrong, true, control)?.is_none() {
            continue;
        }
        let original = restore_from(text, wrong, false, control)?;
        if original.is_some() {
            return Ok(original);
        }
    }
    Ok(None)
}

/// Restores a text that a program read with one encoding. The end of a part can be inside
/// a character.
fn restore_from(
    text: &str,
    wrong: &'static Encoding,
    is_part: bool,
    control: &Control,
) -> Result<Option<Original>, Problem> {
    let Some(bytes) = original_bytes(text, wrong, control)? else {
        return Ok(None);
    };
    let decoded = charset::decode(&bytes, 0, UTF_8, control)?;
    let is_correct = |c: &char| !c.is_ascii() && *c != char::REPLACEMENT_CHARACTER;
    let correct = decoded.text.chars().filter(is_correct);
    let (count, length) = correct.fold((0, 0), |(count, length), character| {
        (count + 1, length + character.len_utf8())
    });
    // Only lost bytes explain a gap.
    let is_plausible = if text.contains(char::REPLACEMENT_CHARACTER) {
        let total = bytes.iter().filter(|byte| !byte.is_ascii()).count();
        count >= CORRECT_COUNT && length * CORRECT_PART >= total
    } else {
        count > 0 && decoded.error_count <= usize::from(is_part)
    };
    if !is_plausible {
        return Ok(None);
    }
    let (text, gaps) = join_gaps(&decoded.text);
    Ok(Some(Original { text, gaps, wrong }))
}

/// Returns a text with one sign for each gap, and the number of the gaps.
fn join_gaps(text: &str) -> (String, usize) {
    let mut joined = String::with_capacity(text.len());
    let mut gaps = 0;
    for character in text.chars() {
        if character == char::REPLACEMENT_CHARACTER {
            if joined.ends_with(character) {
                continue;
            }
            gaps += 1;
        }
        joined.push(character);
    }
    (joined, gaps)
}

/// Returns the bytes that the program read, or `None` if the encoding cannot be the
/// reason. A lost byte becomes `0xFF`, which UTF-8 never uses.
fn original_bytes(
    text: &str,
    wrong: &'static Encoding,
    control: &Control,
) -> Result<Option<Vec<u8>>, Problem> {
    let mut bytes = Vec::with_capacity(text.len());
    for (index, character) in text.chars().enumerate() {
        if index % 1024 == 0 {
            control.check()?;
        }
        if character.is_ascii() {
            bytes.push(character as u8);
            continue;
        }
        if character == char::REPLACEMENT_CHARACTER {
            bytes.push(0xFF);
            continue;
        }
        let mut buffer = [0; 4];
        let (encoded, _, is_missing) = wrong.encode(character.encode_utf8(&mut buffer));
        if !is_missing {
            bytes.extend_from_slice(&encoded);
            continue;
        }
        // Some programs use ISO-8859-1, which has the same numbers as Unicode.
        match u8::try_from(character) {
            Ok(byte) if wrong == WINDOWS_1252 => bytes.push(byte),
            _ => return Ok(None),
        }
    }
    Ok(Some(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn restored(text: &str) -> Option<(String, usize)> {
        let original = restore(text, &Control::default()).unwrap()?;
        Some((original.text, original.gaps))
    }

    #[test]
    fn a_text_from_windows_1252_is_complete() {
        // The values are the output of `TextDecoder` in Node.js and of Python 3.15.
        let text = "æ–‡å\u{ad}—åŒ–ã\u{81}‘ã\u{81}®ãƒ†ã‚¹ãƒˆ";
        assert_eq!(restored(text), Some(("文字化けのテスト".to_owned(), 0)));
        assert_eq!(restored("CafÃ©"), Some(("Café".to_owned(), 0)));
        // The control characters are from ISO-8859-1.
        assert_eq!(restored("ã\u{81}\u{82}"), Some(("あ".to_owned(), 0)));
    }

    #[test]
    fn a_long_text_is_complete() {
        let text = "CafÃ© ".repeat(START);
        assert_eq!(restored(&text), Some(("Café ".repeat(START), 0)));
        assert_eq!(restored(&"日本語の文章".repeat(START)), None);
    }

    #[test]
    fn a_text_from_shift_jis_can_have_gaps() {
        // The value is the output of `TextDecoder` in Node.js.
        assert_eq!(
            restored("譁\u{fffd}ｭ怜喧縺代\u{fffd}繝\u{fffd}せ繝\u{fffd}"),
            Some(("\u{fffd}化け\u{fffd}".to_owned(), 2))
        );
    }

    #[test]
    fn a_usual_text_stays() {
        for text in [
            "",
            "abc",
            "Café “déjà vu”",
            "文字化けのテスト",
            "文字\u{fffd}化けのテスト\u{fffd}です。",
            "安全な日本語の文章\u{fffd}",
            "Привет",
            "한국어",
            "🧰",
        ] {
            assert_eq!(restored(text), None, "{text}");
        }
    }
}
