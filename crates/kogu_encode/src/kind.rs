//! The type of bytes, from their signature.

use std::borrow::Cow;

/// The type of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kind {
    /// The name for the user, such as `PNG image`.
    pub name: &'static str,
    /// The media type.
    pub media_type: &'static str,
    /// The extension of a file without a dot.
    pub extension: &'static str,
    /// Whether the window can show the bytes as an image.
    pub is_picture: bool,
}

const fn kind(name: &'static str, media_type: &'static str, extension: &'static str) -> Kind {
    Kind {
        name,
        media_type,
        extension,
        is_picture: false,
    }
}

const fn picture(name: &'static str, media_type: &'static str, extension: &'static str) -> Kind {
    Kind {
        is_picture: true,
        ..kind(name, media_type, extension)
    }
}

const TEXT: Kind = kind("Text", "text/plain", "txt");
const BINARY: Kind = kind("Binary data", "application/octet-stream", "bin");
const SVG: Kind = picture("SVG image", "image/svg+xml", "svg");
const HTML: Kind = kind("HTML", "text/html", "html");
const XML: Kind = kind("XML", "application/xml", "xml");
const JSON: Kind = kind("JSON", "application/json", "json");
pub const GZIP: Kind = kind("gzip data", "application/gzip", "gz");
pub const ZSTD: Kind = kind("Zstandard data", "application/zstd", "zst");

/// The position of a signature, its bytes, and the type. A signature has at least three
/// bytes, because shorter ones also occur at the start of other data.
const SIGNATURES: &[(usize, &[u8], Kind)] = &[
    (
        0,
        b"\x89PNG\r\n\x1a\n",
        picture("PNG image", "image/png", "png"),
    ),
    (
        0,
        b"\xff\xd8\xff",
        picture("JPEG image", "image/jpeg", "jpg"),
    ),
    (0, b"GIF87a", picture("GIF image", "image/gif", "gif")),
    (0, b"GIF89a", picture("GIF image", "image/gif", "gif")),
    (8, b"WEBP", picture("WebP image", "image/webp", "webp")),
    (0, b"II*\0", picture("TIFF image", "image/tiff", "tiff")),
    (0, b"MM\0*", picture("TIFF image", "image/tiff", "tiff")),
    (4, b"ftypheic", kind("HEIC image", "image/heic", "heic")),
    (4, b"ftypavif", kind("AVIF image", "image/avif", "avif")),
    (4, b"ftyp", kind("MPEG-4 file", "video/mp4", "mp4")),
    (0, b"%PDF-", kind("PDF document", "application/pdf", "pdf")),
    (0, b"\x1f\x8b\x08", GZIP),
    (0, b"\x28\xb5\x2f\xfd", ZSTD),
    (
        0,
        b"PK\x03\x04",
        kind("ZIP archive", "application/zip", "zip"),
    ),
    (
        0,
        b"PK\x05\x06",
        kind("ZIP archive", "application/zip", "zip"),
    ),
    (0, b"BZh", kind("bzip2 data", "application/x-bzip2", "bz2")),
    (0, b"\xfd7zXZ\0", kind("xz data", "application/x-xz", "xz")),
    (
        0,
        b"7z\xbc\xaf\x27\x1c",
        kind("7-Zip archive", "application/x-7z-compressed", "7z"),
    ),
    (0, b"wOF2", kind("WOFF2 font", "font/woff2", "woff2")),
    (0, b"wOFF", kind("WOFF font", "font/woff", "woff")),
    (
        0,
        b"\0asm",
        kind("WebAssembly module", "application/wasm", "wasm"),
    ),
    (
        0,
        b"SQLite format 3\0",
        kind("SQLite database", "application/vnd.sqlite3", "sqlite"),
    ),
    (
        0,
        b"\xcf\xfa\xed\xfe",
        kind("Mach-O file", "application/octet-stream", "bin"),
    ),
    (
        0,
        b"\x7fELF",
        kind("ELF file", "application/octet-stream", "elf"),
    ),
    (0, b"OggS", kind("Ogg file", "audio/ogg", "ogg")),
    (0, b"ID3", kind("MP3 audio", "audio/mpeg", "mp3")),
    (8, b"WAVE", kind("WAVE audio", "audio/wav", "wav")),
];

/// The position of the length in a BMP file. The signature has only two bytes, so the
/// length decides.
const BMP_LENGTH: std::ops::Range<usize> = 2..6;

/// The part of a text that shows whether the text is SVG or HTML.
const MARKUP_START: usize = 1024;

/// Returns the type of bytes with a signature. A text has no signature.
pub fn from_signature(bytes: &[u8]) -> Option<Kind> {
    let found = SIGNATURES.iter().find(|(start, signature, _)| {
        let is_riff = !matches!(*signature, b"WEBP" | b"WAVE") || bytes.starts_with(b"RIFF");
        is_riff
            && bytes
                .get(*start..)
                .is_some_and(|rest| rest.starts_with(signature))
    });
    if let Some((_, _, kind)) = found {
        return Some(*kind);
    }
    let length = bytes.get(BMP_LENGTH)?;
    let length = u32::from_le_bytes(length.try_into().ok()?);
    let is_bmp = bytes.starts_with(b"BM") && usize::try_from(length) == Ok(bytes.len());
    is_bmp.then_some(picture("BMP image", "image/bmp", "bmp"))
}

/// Returns the type of bytes: the type of the signature, the type of the text, or the
/// type for all other data.
pub fn of(bytes: &[u8]) -> Kind {
    match (from_signature(bytes), readable(bytes)) {
        // Some signatures are letters, so a text can start with them. A PDF document can
        // have only readable characters.
        (Some(kind), text) if text.is_none() || kind.extension == "pdf" => kind,
        (_, Some(text)) => of_text(text),
        (_, None) => BINARY,
    }
}

fn of_text(text: &str) -> Kind {
    let text = text.trim_start_matches('\u{feff}').trim();
    let end = text.floor_char_boundary(MARKUP_START);
    let start = text[..end].to_ascii_lowercase();
    if start.starts_with("<!doctype html") || start.starts_with("<html") {
        return HTML;
    }
    if start.starts_with("<svg") {
        return SVG;
    }
    if start.starts_with("<?xml") || start.starts_with("<!doctype svg") {
        return if start.contains("<svg") { SVG } else { XML };
    }
    let is_json =
        text.starts_with(['{', '[']) && serde_json::from_str::<serde::de::IgnoredAny>(text).is_ok();
    if is_json { JSON } else { TEXT }
}

/// Returns the bytes as a text that the user can read. A text with control characters is
/// binary data, except for the ends of lines, tabs, form feeds, and terminal colors.
pub fn readable(bytes: &[u8]) -> Option<&str> {
    let is_control = |byte: &u8| matches!(byte, 0..=8 | 11 | 14..=26 | 28..=31 | 127);
    if bytes.iter().any(is_control) {
        return None;
    }
    std::str::from_utf8(bytes).ok()
}

/// Returns the media type for a `data:` URL. A text with other characters than ASCII
/// needs the name of its encoding.
pub fn media_type(bytes: &[u8], extension: Option<&str>) -> Cow<'static, str> {
    let found = of(bytes);
    let media_type = match extension.map(str::to_ascii_lowercase).as_deref() {
        Some("css") if found == TEXT => "text/css",
        Some("js" | "mjs") if found == TEXT => "text/javascript",
        Some("csv") if found == TEXT => "text/csv",
        Some("md") if found == TEXT => "text/markdown",
        _ => found.media_type,
    };
    if media_type.starts_with("text/") && !bytes.is_ascii() {
        Cow::Owned(format!("{media_type};charset=utf-8"))
    } else {
        Cow::Borrowed(media_type)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signature_shows_the_type() {
        let name = |bytes: &[u8]| of(bytes).name;
        assert_eq!(name(b"\x89PNG\r\n\x1a\n...."), "PNG image");
        assert_eq!(name(b"RIFF\x04\0\0\0WEBPVP8 "), "WebP image");
        assert_eq!(name(b"XXXX\x04\0\0\0WEBPVP8 \0"), "Binary data");
        assert_eq!(name(b"RIFF\x04\0\0\0WAVEfmt "), "WAVE audio");
        assert_eq!(name(b"\0\0\0\x18ftypheic"), "HEIC image");
        assert_eq!(name(b"%PDF-1.7\n"), "PDF document");
        assert_eq!(name(b"BM\x08\0\0\0\0\0"), "BMP image");
        assert_eq!(name(b"BM is a text"), "Text");
        assert_eq!(name(b"ID3 is a text"), "Text");
        assert_eq!(name(b"ID3\x04\0"), "MP3 audio");
        assert_eq!(name(b"\0\x01"), "Binary data");
        assert_eq!(name(b"\xff"), "Binary data");
        assert_eq!(name(b""), "Text");
    }

    #[test]
    fn the_content_shows_the_type_of_a_text() {
        assert_eq!(of(b"\xef\xbb\xbf<!DOCTYPE html><p>").name, "HTML");
        assert_eq!(
            of(b"<svg xmlns='http://www.w3.org/2000/svg'/>").name,
            "SVG image"
        );
        assert_eq!(
            of(b"<?xml version='1.0'?><!-- a --><svg/>").name,
            "SVG image"
        );
        assert_eq!(of(b"<?xml version='1.0'?><a/>").name, "XML");
        assert_eq!(of(b"{\"a\": [1]}").name, "JSON");
        assert_eq!(of(b"{a}").name, "Text");
    }

    #[test]
    fn a_media_type_has_the_encoding_of_the_text() {
        assert_eq!(media_type(b"a", None), "text/plain");
        assert_eq!(
            media_type("値".as_bytes(), None),
            "text/plain;charset=utf-8"
        );
        assert_eq!(media_type(b"a{}", Some("CSS")), "text/css");
        assert_eq!(media_type(b"\xff", Some("css")), "application/octet-stream");
    }
}
