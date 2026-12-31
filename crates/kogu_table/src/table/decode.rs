//! Finds the encoding of a file.

use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE};
use kogu_tool::Problem;

/// The part of a file that decides about UTF-16 without a mark, in bytes.
const HEAD: usize = 4096;
/// The first bytes of a workbook of Excel and of each other ZIP file.
const ZIP_START: &[u8] = b"PK\x03\x04";

/// The text of a file.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Decoded {
    pub text: String,
    /// The name of the encoding.
    pub encoding: String,
    /// Some bytes are no characters in the encoding.
    pub has_errors: bool,
}

/// Reads the bytes of a file as a text.
///
/// # Errors
///
/// Returns a problem if the bytes are no text.
pub(crate) fn decode(bytes: &[u8]) -> Result<Decoded, Problem> {
    if bytes.starts_with(ZIP_START) {
        return Err(
            Problem::new("The file is a workbook or an archive, and no text.")
                .hint("Save the sheet as CSV in the spreadsheet app first."),
        );
    }
    let encoding = Encoding::for_bom(bytes)
        .map(|(encoding, _)| encoding)
        .or_else(|| std::str::from_utf8(bytes).is_ok().then_some(UTF_8))
        .filter(|encoding| *encoding != UTF_8 || !bytes.contains(&0))
        .or_else(|| without_mark(bytes))
        .unwrap_or_else(|| {
            let mut detector = EncodingDetector::new(Iso2022JpDetection::Allow);
            detector.feed(bytes, true);
            detector.guess(None, Utf8Detection::Allow)
        });
    let (text, encoding, has_errors) = encoding.decode(bytes);
    if text.contains('\0') {
        return Err(Problem::new("The file contains bytes that are no text.")
            .hint("Choose a file with CSV, TSV, or JSON."));
    }
    Ok(Decoded {
        text: text.into_owned(),
        encoding: encoding.name().to_owned(),
        has_errors,
    })
}

/// Finds UTF-16 without a mark. Its line breaks, separators, and digits have a zero byte
/// always at the same side.
fn without_mark(bytes: &[u8]) -> Option<&'static Encoding> {
    let head = &bytes[..bytes.len().min(HEAD)];
    let zeros = |start: usize| {
        let bytes = head.iter().skip(start).step_by(2);
        bytes.filter(|byte| **byte == 0).count()
    };
    let (even, odd) = (zeros(0), zeros(1));
    if odd > 0 && even == 0 {
        Some(UTF_16LE)
    } else if even > 0 && odd == 0 {
        Some(UTF_16BE)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "名前,都市\n佐藤 陽菜,札幌市\n鈴木 蓮,横浜市\n";

    /// The bytes are the output of `iconv` for the first line.
    #[test]
    fn the_encodings_of_japanese_files_are_known() {
        let shift_jis = b"\x96\xbc\x91\x4f,\x93\x73\x8e\x73\n";
        let decoded = decode(shift_jis).unwrap();
        assert_eq!(decoded.text, "名前,都市\n");
        assert_eq!(decoded.encoding, "Shift_JIS");
        let euc_jp = b"\xcc\xbe\xc1\xb0,\xc5\xd4\xbb\xd4\n";
        let decoded = decode(euc_jp).unwrap();
        assert_eq!(decoded.text, "名前,都市\n");
        assert_eq!(decoded.encoding, "EUC-JP");
    }

    #[test]
    fn each_encoding_gives_the_same_text() {
        for encoding in [encoding_rs::SHIFT_JIS, encoding_rs::EUC_JP, UTF_8] {
            let (bytes, ..) = encoding.encode(TEXT);
            let decoded = decode(&bytes).unwrap();
            assert_eq!(decoded.text, TEXT);
            assert_eq!(decoded.encoding, encoding.name());
            assert!(!decoded.has_errors);
        }
        for mark in ["", "\u{feff}"] {
            let units: Vec<u16> = format!("{mark}{TEXT}").encode_utf16().collect();
            let little: Vec<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
            let big: Vec<u8> = units.iter().flat_map(|unit| unit.to_be_bytes()).collect();
            assert_eq!(decode(&little).unwrap().text, TEXT);
            assert_eq!(decode(&little).unwrap().encoding, "UTF-16LE");
            assert_eq!(decode(&big).unwrap().text, TEXT);
            assert_eq!(decode(&big).unwrap().encoding, "UTF-16BE");
        }
        assert_eq!(decode("\u{feff}a".as_bytes()).unwrap().text, "a");
        assert_eq!(decode(b"").unwrap().text, "");
    }

    #[test]
    fn a_western_file_keeps_its_letters() {
        let decoded = decode(b"nom,ville\nZo\xe9,Orl\xe9ans\nRen\xe9e,Nancy\n").unwrap();
        assert_eq!(decoded.text, "nom,ville\nZoé,Orléans\nRenée,Nancy\n");
        assert_eq!(decoded.encoding, "windows-1252");
    }

    #[test]
    fn a_file_without_text_is_a_problem() {
        assert!(decode(b"PK\x03\x04abc").unwrap_err().hint.contains("CSV"));
        assert!(decode(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0").is_err());
    }
}
