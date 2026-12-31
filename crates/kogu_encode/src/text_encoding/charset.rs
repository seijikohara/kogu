//! The encodings of text, and the functions that detect, read, and write them.

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use encoding_rs::{DecoderResult, Encoding, ISO_2022_JP, UTF_8, UTF_16BE, UTF_16LE};
use kogu_tool::{Choice, Control, Problem};

/// The part of long data that decides about the encoding, in bytes.
const DETECTED_START: usize = 1_000_000;
/// The tools ask for a cancellation after each part of the data, in bytes.
const PART: usize = 1 << 20;
/// The highest number of positions in the result. The number of the errors is exact.
pub const POSITIONS_LIMIT: usize = 1_000;

/// An encoding for the choices, with the script or the language that uses it.
macro_rules! charsets {
    ($($id:literal $label:literal $encoding:ident,)*) => {
        /// The encodings in the order of the choices.
        pub const CHARSETS: &[Choice] = &[$(Choice::new($id, $label)),*];

        /// Returns the encoding of a selected choice.
        pub fn from_id(id: &str) -> Option<&'static Encoding> {
            match id {
                $($id => Some(encoding_rs::$encoding),)*
                _ => None,
            }
        }
    };
}

charsets!(
    "utf-8" "UTF-8" UTF_8,
    "utf-16le" "UTF-16 LE" UTF_16LE,
    "utf-16be" "UTF-16 BE" UTF_16BE,
    "shift_jis" "Shift_JIS (Japanese)" SHIFT_JIS,
    "euc-jp" "EUC-JP (Japanese)" EUC_JP,
    "iso-2022-jp" "ISO-2022-JP (Japanese)" ISO_2022_JP,
    "gb18030" "GB18030 (Chinese)" GB18030,
    "gbk" "GBK (Chinese)" GBK,
    "big5" "Big5 (Chinese)" BIG5,
    "euc-kr" "EUC-KR (Korean)" EUC_KR,
    "windows-1252" "Windows-1252 (Western)" WINDOWS_1252,
    "iso-8859-15" "ISO-8859-15 (Western)" ISO_8859_15,
    "windows-1250" "Windows-1250 (Central Europe)" WINDOWS_1250,
    "windows-1251" "Windows-1251 (Cyrillic)" WINDOWS_1251,
    "koi8-r" "KOI8-R (Cyrillic)" KOI8_R,
    "koi8-u" "KOI8-U (Cyrillic)" KOI8_U,
    "ibm866" "IBM866 (Cyrillic)" IBM866,
    "windows-1253" "Windows-1253 (Greek)" WINDOWS_1253,
    "windows-1254" "Windows-1254 (Turkish)" WINDOWS_1254,
    "windows-1255" "Windows-1255 (Hebrew)" WINDOWS_1255,
    "windows-1256" "Windows-1256 (Arabic)" WINDOWS_1256,
    "windows-874" "Windows-874 (Thai)" WINDOWS_874,
);

/// Returns the usual name of an encoding, without the language.
pub fn name(encoding: &'static Encoding) -> &'static str {
    let id = encoding.name().to_ascii_lowercase();
    let label = CHARSETS.iter().find(|charset| charset.id == id);
    label.map_or(encoding.name(), |charset| {
        charset.label.split(" (").next().unwrap_or_default()
    })
}

/// Returns the encoding of data, and how the function found it. A part of a file can end
/// inside a character.
pub fn detect(bytes: &[u8], is_part: bool) -> (&'static Encoding, &'static str) {
    if let Some((encoding, _)) = Encoding::for_bom(bytes) {
        return (encoding, "from the byte order mark");
    }
    let start = &bytes[..bytes.len().min(DETECTED_START)];
    if let Some(encoding) = detect_utf16(start) {
        return (encoding, "from the zeros between the letters");
    }
    // The escape selects the characters of the Japanese standard JIS X 0208.
    let has_japanese = start
        .windows(3)
        .any(|part| matches!(part, [0x1B, b'$', b'@' | b'B']));
    if bytes.is_ascii() {
        return if has_japanese {
            (ISO_2022_JP, "from the escapes for Japanese characters")
        } else {
            (UTF_8, "because all characters are ASCII")
        };
    }
    if std::str::from_utf8(bytes).is_ok() {
        return (UTF_8, "because all bytes follow its rules");
    }
    let mut detector = EncodingDetector::new(Iso2022JpDetection::Deny);
    detector.feed(start, start.len() == bytes.len() && !is_part);
    let encoding = detector.guess(None, Utf8Detection::Deny);
    (encoding, "from the frequency of the bytes")
}

/// Returns the byte order of UTF-16 without a mark. The first 256 characters have a zero
/// as one of their two bytes.
fn detect_utf16(bytes: &[u8]) -> Option<&'static Encoding> {
    let (units, _) = bytes.as_chunks::<2>();
    // The two orders differ clearly if a tenth of the characters has a zero.
    let needed = (units.len() / 10).max(1);
    let high = units.iter().filter(|unit| unit[0] == 0).count();
    let low = units.iter().filter(|unit| unit[1] == 0).count();
    let encoding = if low >= needed && low > high * 10 {
        UTF_16LE
    } else if high >= needed && high > low * 10 {
        UTF_16BE
    } else {
        return None;
    };
    let read = |unit: &[u8; 2]| {
        if encoding == UTF_16LE {
            u16::from_le_bytes(*unit)
        } else {
            u16::from_be_bytes(*unit)
        }
    };
    let is_text = |unit: &[u8; 2]| !matches!(read(unit), 0..=8 | 14..=26 | 28..=31);
    units.iter().all(is_text).then_some(encoding)
}

/// A decoded text.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Decoded {
    /// The text. U+FFFD is at the place of the bytes without a character.
    pub text: String,
    /// The first ranges of bytes without a character.
    pub errors: Vec<Range<usize>>,
    /// The number of all ranges.
    pub error_count: usize,
}

/// Reads data without its byte order mark. `start` is the position of the data in the
/// source.
///
/// # Errors
///
/// Returns a problem if the user canceled the tool.
pub fn decode(
    bytes: &[u8],
    start: usize,
    encoding: &'static Encoding,
    control: &Control,
) -> Result<Decoded, Problem> {
    let mut decoder = encoding.new_decoder_without_bom_handling();
    let mut decoded = Decoded::default();
    let mut position = 0;
    loop {
        control.check()?;
        let end = bytes.len().min(position + PART);
        let part = &bytes[position..end];
        let is_last = end == bytes.len();
        // `None` means that the length does not fit into a number of 64 bits.
        let length = decoder.max_utf8_buffer_length_without_replacement(part.len());
        decoded.text.reserve(length.unwrap_or(part.len() * 3));
        let (result, read) =
            decoder.decode_to_string_without_replacement(part, &mut decoded.text, is_last);
        position += read;
        match result {
            DecoderResult::InputEmpty if is_last => return Ok(decoded),
            DecoderResult::InputEmpty | DecoderResult::OutputFull => {}
            DecoderResult::Malformed(length, after) => {
                decoded.text.push(char::REPLACEMENT_CHARACTER);
                decoded.error_count += 1;
                if decoded.errors.len() < POSITIONS_LIMIT {
                    let end = start + position - usize::from(after);
                    decoded.errors.push(end - usize::from(length)..end);
                }
            }
        }
    }
}

/// A text in another encoding.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Encoded {
    /// The bytes. They do not contain the missing characters.
    pub bytes: Vec<u8>,
    /// The characters that the encoding cannot write as they are. The value is the
    /// character that a program reads later, or `None` if the character is missing.
    pub changes: HashMap<char, Option<char>>,
}

/// Writes a text.
///
/// # Errors
///
/// Returns a problem if the user canceled the tool.
pub fn encode(
    text: &str,
    encoding: &'static Encoding,
    control: &Control,
) -> Result<Encoded, Problem> {
    if encoding == UTF_8 {
        return Ok(Encoded {
            bytes: text.as_bytes().to_vec(),
            ..Encoded::default()
        });
    }
    if encoding == UTF_16LE || encoding == UTF_16BE {
        let units = text.encode_utf16();
        let bytes = if encoding == UTF_16LE {
            units.flat_map(u16::to_le_bytes).collect()
        } else {
            units.flat_map(u16::to_be_bytes).collect()
        };
        return Ok(Encoded {
            bytes,
            ..Encoded::default()
        });
    }
    // The encoder searches each character in a long table, so the function asks for each
    // character only once.
    let characters: HashSet<char> = text.chars().collect();
    let mut table = HashMap::with_capacity(characters.len());
    let mut changes = HashMap::new();
    for character in characters {
        control.check()?;
        let mut buffer = [0; 4];
        let source: &str = character.encode_utf8(&mut buffer);
        let (bytes, _, is_missing) = encoding.encode(source);
        if is_missing {
            changes.insert(character, None);
            continue;
        }
        let (result, _) = encoding.decode_without_bom_handling(&bytes);
        if result != source {
            changes.insert(character, result.chars().next());
        }
        table.insert(character, bytes.into_owned());
    }
    let bytes = if encoding == ISO_2022_JP {
        // The bytes of a character depend on the characters before it.
        let present: String = text.chars().filter(|c| table.contains_key(c)).collect();
        encoding.encode(&present).0.into_owned()
    } else {
        let bytes = text.chars().filter_map(|c| table.get(&c));
        bytes.flatten().copied().collect()
    };
    Ok(Encoded { bytes, changes })
}

#[cfg(test)]
mod tests {
    use data_encoding::HEXLOWER;
    use encoding_rs::{
        BIG5, EUC_JP, EUC_KR, KOI8_R, KOI8_U, SHIFT_JIS, WINDOWS_1251, WINDOWS_1252,
    };

    use super::*;

    /// The values are the output of the codecs `cp932`, `euc_jp`, `iso2022_jp`,
    /// `utf-16-le`, `gbk`, `big5`, `cp949`, `cp1251`, `koi8_r`, and `cp1252` in Python 3.15.
    const JAPANESE: &str = "こんにちは、世界。\r\nテスト\n";
    fn samples() -> Vec<(&'static Encoding, &'static str, &'static str)> {
        let russian = "Привет, мир. Сегодня хорошая погода.";
        vec![
            (
                SHIFT_JIS,
                JAPANESE,
                "82b182f182c982bf82cd814190a28a4581420d0a8365835883670a",
            ),
            (
                EUC_JP,
                JAPANESE,
                "a4b3a4f3a4cba4c1a4cfa1a2c0a4b3a6a1a30d0aa5c6a5b9a5c80a",
            ),
            (
                ISO_2022_JP,
                JAPANESE,
                "1b244224332473244b2441244f21224024332621231b28420d0a1b24422546253925481b28420a",
            ),
            (
                BIG5,
                "你好，世界。今天天氣很好。",
                "a741a66ea141a540acc9a143a4b5a4d1a4d1aef0abdca66ea143",
            ),
            (
                EUC_KR,
                "안녕하세요 세계. 오늘은 날씨가 좋습니다.",
                "bec8b3e7c7cfbcbcbfe420bcbcb0e82e20bfc0b4c3c0ba20b3afbebeb0a120c1c1bdc0b4cfb4d92e",
            ),
            (
                WINDOWS_1251,
                russian,
                "cff0e8e2e5f22c20ece8f02e20d1e5e3eee4edff20f5eef0eef8e0ff20efeee3eee4e02e",
            ),
            (
                KOI8_R,
                russian,
                "f0d2c9d7c5d42c20cdc9d22e20f3c5c7cfc4ced120c8cfd2cfdbc1d120d0cfc7cfc4c12e",
            ),
            (
                WINDOWS_1252,
                "Café “déjà vu” – 5 €",
                "436166e9209364e96ae020767594209620352080",
            ),
        ]
    }

    fn bytes(text: &str) -> Vec<u8> {
        HEXLOWER.decode(text.as_bytes()).unwrap()
    }

    fn read(bytes: &[u8], encoding: &'static Encoding) -> Decoded {
        decode(bytes, 0, encoding, &Control::default()).unwrap()
    }

    #[test]
    fn each_encoding_has_the_bytes_of_python() {
        for (encoding, text, hex) in samples() {
            let bytes = bytes(hex);
            let decoded = read(&bytes, encoding);
            assert_eq!(decoded.text, text);
            assert_eq!(decoded.error_count, 0);
            let encoded = encode(text, encoding, &Control::default()).unwrap();
            assert_eq!(encoded.bytes, bytes, "{}", encoding.name());
            assert!(encoded.changes.is_empty());
        }
    }

    #[test]
    fn the_tool_detects_each_encoding() {
        for (encoding, _, hex) in samples() {
            // The letters of Russian are equal in both encodings.
            let expected = if encoding == KOI8_R { KOI8_U } else { encoding };
            assert_eq!(detect(&bytes(hex), false).0, expected);
        }
        // GB18030 contains all characters of GBK, and the detector returns the older one.
        let chinese = "c4e3bac3a3accac0bde7a1a3bdf1ccecccecc6f8badcbac3a1a3";
        assert_eq!(name(detect(&bytes(chinese), false).0), "GBK");
        assert_eq!(detect(JAPANESE.as_bytes(), false).0, UTF_8);
        assert_eq!(detect(b"abc", false).0, UTF_8);
        assert_eq!(detect(b"", false).0, UTF_8);
        for encoding in [UTF_16LE, UTF_16BE] {
            let text = "これは a test です。\n";
            let encoded = encode(text, encoding, &Control::default()).unwrap();
            assert_eq!(detect(&encoded.bytes, false).0, encoding);
            assert_eq!(read(&encoded.bytes, encoding).text, text);
        }
        assert_eq!(detect(b"\xff\xfea\0", false).0, UTF_16LE);
        assert_eq!(detect(b"\xfe\xff\0a", false).0, UTF_16BE);
        assert_eq!(detect(b"\xef\xbb\xbfa", false).0, UTF_8);
    }

    #[test]
    fn wrong_bytes_have_positions() {
        let decoded = read(b"a\xffb\xe3\x81c\xe3", UTF_8);
        assert_eq!(decoded.text, "a\u{fffd}b\u{fffd}c\u{fffd}");
        assert_eq!(decoded.errors, [1..2, 3..5, 6..7]);
        // The second byte is ASCII, so it stays.
        let decoded = read(b"\x82\xa0\x82\n", SHIFT_JIS);
        assert_eq!(decoded.text, "あ\u{fffd}\n");
        assert_eq!(decoded.errors.first(), Some(&(2..3)));
        let decoded = decode(b"a\xff", 3, UTF_8, &Control::default()).unwrap();
        assert_eq!(decoded.errors.first(), Some(&(4..5)));
        let many = read(&vec![0xFF; POSITIONS_LIMIT + 5], UTF_8);
        assert_eq!(many.errors.len(), POSITIONS_LIMIT);
        assert_eq!(many.error_count, POSITIONS_LIMIT + 5);
    }

    #[test]
    fn long_data_is_complete() {
        let text = "あいう\n".repeat(PART / 5);
        for encoding in [UTF_8, UTF_16BE, EUC_JP, ISO_2022_JP] {
            let encoded = encode(&text, encoding, &Control::default()).unwrap();
            let decoded = read(&encoded.bytes, encoding);
            assert!(decoded.text == text, "{}", encoding.name());
            assert_eq!(decoded.error_count, 0);
        }
    }

    #[test]
    fn missing_and_similar_characters_are_known() {
        let control = Control::default();
        let encoded = encode("a🧰¥あ", SHIFT_JIS, &control).unwrap();
        assert_eq!(encoded.bytes, b"a\x5c\x82\xa0");
        assert_eq!(encoded.changes.len(), 2);
        assert_eq!(encoded.changes[&'🧰'], None);
        assert_eq!(encoded.changes[&'¥'], Some('\\'));
        let encoded = encode("あ🧰い", ISO_2022_JP, &control).unwrap();
        assert_eq!(read(&encoded.bytes, ISO_2022_JP).text, "あい");
    }

    #[test]
    fn each_choice_has_an_encoding() {
        for charset in CHARSETS {
            let encoding = from_id(charset.id).unwrap();
            assert_eq!(encoding.name().to_ascii_lowercase(), charset.id);
            assert!(charset.label.starts_with(name(encoding)));
        }
    }
}
