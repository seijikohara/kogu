//! The type of a file, from the bytes at its start.

/// The type of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kind {
    /// The name for the user, such as `PNG image`.
    pub name: &'static str,
    /// The lowercase extensions without a dot. The first one is the most common.
    pub extensions: &'static [&'static str],
}

const fn kind(name: &'static str, extensions: &'static [&'static str]) -> Kind {
    Kind { name, extensions }
}

/// The position of a signature, its bytes, and the type. The first match wins, so a
/// special form is before the general one.
const SIGNATURES: &[(usize, &[u8], Kind)] = &[
    (0, b"\x89PNG\r\n\x1a\n", kind("PNG image", &["png", "apng"])),
    (
        0,
        b"\xff\xd8\xff",
        kind("JPEG image", &["jpg", "jpeg", "jpe", "jfif"]),
    ),
    (0, b"GIF87a", kind("GIF image", &["gif"])),
    (0, b"GIF89a", kind("GIF image", &["gif"])),
    (8, b"WEBP", kind("WebP image", &["webp"])),
    (8, b"WAVE", kind("WAV audio", &["wav", "wave"])),
    (8, b"AVI ", kind("AVI video", &["avi"])),
    // Many cameras save their raw images as TIFF files.
    (
        0,
        b"II*\0",
        kind(
            "TIFF image",
            &["tiff", "tif", "dng", "nef", "arw", "cr2", "raw"],
        ),
    ),
    (
        0,
        b"MM\0*",
        kind(
            "TIFF image",
            &["tiff", "tif", "dng", "nef", "arw", "cr2", "raw"],
        ),
    ),
    (0, b"8BPS", kind("Photoshop document", &["psd", "psb"])),
    (0, b"icns", kind("macOS icon", &["icns"])),
    (0, b"\0\0\x01\0", kind("Windows icon", &["ico"])),
    (4, b"ftypheic", HEIC),
    (4, b"ftypheix", HEIC),
    (4, b"ftypmif1", HEIC),
    (4, b"ftypavif", kind("AVIF image", &["avif"])),
    (4, b"ftypqt  ", kind("QuickTime video", &["mov", "qt"])),
    (4, b"ftypM4A ", kind("MPEG-4 audio", &["m4a", "m4b", "m4r"])),
    (4, b"ftypcrx ", kind("Canon raw image", &["cr3"])),
    (
        4,
        b"ftyp",
        kind("MPEG-4 file", &["mp4", "m4v", "m4a", "mov", "3gp", "heif"]),
    ),
    (
        0,
        b"\x1a\x45\xdf\xa3",
        kind("Matroska video", &["mkv", "webm", "mka"]),
    ),
    (0, b"ID3", kind("MP3 audio", &["mp3"])),
    (0, b"\xff\xfb", kind("MP3 audio", &["mp3"])),
    (0, b"\xff\xf3", kind("MP3 audio", &["mp3"])),
    (0, b"fLaC", kind("FLAC audio", &["flac"])),
    (
        0,
        b"OggS",
        kind("Ogg audio or video", &["ogg", "oga", "ogv", "opus"]),
    ),
    (0, b"%PDF-", kind("PDF document", &["pdf", "ai"])),
    (0, b"%!PS", kind("PostScript document", &["ps", "eps"])),
    (0, b"{\\rtf", kind("Rich text", &["rtf"])),
    (
        0,
        b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1",
        kind("Microsoft document", &["doc", "xls", "ppt", "msi", "msg"]),
    ),
    (0, b"PK\x03\x04", ZIP),
    (0, b"PK\x05\x06", ZIP),
    (0, b"PK\x07\x08", ZIP),
    (
        0,
        b"\x1f\x8b\x08",
        kind("gzip data", &["gz", "tgz", "svgz"]),
    ),
    (0, b"BZh", kind("bzip2 data", &["bz2", "tbz2", "tbz"])),
    (0, b"\xfd7zXZ\0", kind("xz data", &["xz", "txz"])),
    (
        0,
        b"\x28\xb5\x2f\xfd",
        kind("Zstandard data", &["zst", "tzst"]),
    ),
    (0, b"\x04\x22\x4d\x18", kind("LZ4 data", &["lz4"])),
    (0, b"7z\xbc\xaf\x27\x1c", kind("7-Zip archive", &["7z"])),
    (0, b"Rar!\x1a\x07", kind("RAR archive", &["rar"])),
    (0, b"xar!", kind("xar archive", &["pkg", "xar", "xip"])),
    (257, b"ustar", kind("tar archive", &["tar"])),
    (0, b"!<arch>\ndebian", kind("Debian package", &["deb"])),
    (
        0,
        b"!<arch>\n",
        kind("Static library", &["a", "lib", "rlib"]),
    ),
    (0, b"\xed\xab\xee\xdb", kind("RPM package", &["rpm"])),
    (0x8001, b"CD001", kind("ISO disk image", &["iso"])),
    (
        0,
        b"SQLite format 3\0",
        kind("SQLite database", &["sqlite", "sqlite3", "db"]),
    ),
    (
        0,
        b"bplist00",
        kind("Binary property list", &["plist", "strings", "nib"]),
    ),
    (0, b"wOF2", kind("WOFF2 font", &["woff2"])),
    (0, b"wOFF", kind("WOFF font", &["woff"])),
    (0, b"OTTO", kind("OpenType font", &["otf"])),
    (0, b"ttcf", kind("Font collection", &["ttc", "otc"])),
    (0, b"\0\x01\0\0\0", kind("TrueType font", &["ttf"])),
    (0, b"\0asm", kind("WebAssembly module", &["wasm"])),
    (
        0,
        b"\x7fELF",
        kind("Linux program", &["so", "o", "elf", "ko"]),
    ),
    (0, b"\xcf\xfa\xed\xfe", MACH_O),
    (0, b"\xce\xfa\xed\xfe", MACH_O),
    (0, b"\xfe\xed\xfa\xcf", MACH_O),
    (0, b"\xfe\xed\xfa\xce", MACH_O),
    (
        0,
        b"MZ",
        kind("Windows program", &["exe", "dll", "sys", "scr"]),
    ),
    (
        0,
        b"\0\0\0\x01Bud1",
        kind("Finder information", &["ds_store"]),
    ),
];

const HEIC: Kind = kind("HEIC image", &["heic", "heif", "hif"]);
/// Many formats are ZIP archives with their own extension.
const ZIP: Kind = kind(
    "ZIP archive",
    &[
        "zip", "docx", "xlsx", "pptx", "odt", "ods", "odp", "epub", "jar", "war", "ear", "apk",
        "aar", "ipa", "whl", "xpi", "nupkg", "vsix", "key", "numbers", "pages", "sketch", "kmz",
        "cbz", "3mf", "usdz",
    ],
);
/// A program or a library for macOS.
pub const MACH_O: Kind = kind("Mach-O file", &["dylib", "bundle", "o", "so"]);
const JAVA: Kind = kind("Java class", &["class"]);

/// The number that separates the two formats with the bytes `CAFEBABE`. A Mach-O file
/// contains a few architectures. A Java class has the version 45 or higher there.
const FIRST_JAVA_VERSION: u32 = 45;

/// Returns the type of a file from its first bytes, or `None` for text and for unknown
/// data.
pub fn of(head: &[u8]) -> Option<Kind> {
    if let Some(rest) = head.strip_prefix(b"\xca\xfe\xba\xbe") {
        let number = u32::from_be_bytes(*rest.first_chunk()?);
        return Some(if number < FIRST_JAVA_VERSION {
            MACH_O
        } else {
            JAVA
        });
    }
    let has_signature = |(start, signature, _): &&(usize, &[u8], Kind)| {
        head.get(*start..)
            .is_some_and(|bytes| bytes.starts_with(signature))
    };
    SIGNATURES
        .iter()
        .find(has_signature)
        .map(|(_, _, kind)| *kind)
}

/// Returns whether each file with the extension starts with a signature. Text files and
/// unknown files have no signature.
pub fn has_signature(extension: &str) -> bool {
    // Old programs save other data with some extensions.
    const LOOSE: &[&str] = &[
        "ai", "db", "key", "msg", "nib", "o", "pages", "plist", "raw", "strings", "sys", "wave",
    ];
    !LOOSE.contains(&extension)
        && (JAVA.extensions.contains(&extension)
            || SIGNATURES
                .iter()
                .any(|(_, _, kind)| kind.extensions.contains(&extension)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signature_gives_the_type() {
        // The specifications of the formats contain the bytes.
        let name = |bytes: &[u8]| of(bytes).map(|kind| kind.name);
        assert_eq!(name(b"\x89PNG\r\n\x1a\n...."), Some("PNG image"));
        assert_eq!(name(b"RIFF\0\0\0\0WEBPVP8 "), Some("WebP image"));
        assert_eq!(name(b"\xca\xfe\xba\xbe\0\0\0\x02"), Some("Mach-O file"));
        assert_eq!(name(b"\xca\xfe\xba\xbe\0\0\0\x41"), Some("Java class"));
        assert_eq!(name(b"\xca\xfe\xba\xbe"), None);
        let mut tar = vec![0; 512];
        tar[257..262].copy_from_slice(b"ustar");
        assert_eq!(name(&tar), Some("tar archive"));
        assert_eq!(name(b"Hello"), None);
        assert_eq!(name(b""), None);
    }

    #[test]
    fn an_extension_of_a_text_needs_no_signature() {
        assert!(has_signature("png") && has_signature("docx") && has_signature("class"));
        assert!(!has_signature("txt") && !has_signature("json") && !has_signature(""));
    }
}
