//! All types with their extensions.

use std::{collections::BTreeMap, sync::LazyLock};

use super::known;

/// The end of the description of a type outside the registry of the IANA.
const NOT_REGISTERED: &str = "not registered";

/// Whether a compression such as gzip makes a content smaller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compressible {
    Yes,
    No,
    /// The type permits both contents.
    Unknown,
}

impl Compressible {
    /// Returns a text for the user.
    pub fn label(self) -> &'static str {
        match self {
            Self::Yes => "Yes",
            Self::No => "No",
            Self::Unknown => "Unknown",
        }
    }
}

/// A type in the list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    /// The extensions without a dot. The usual one is first.
    pub extensions: Vec<&'static str>,
    /// What the content is. Empty for a rare type.
    pub description: &'static str,
}

impl Entry {
    /// Returns the extensions with dots.
    pub fn extension_list(&self) -> String {
        let extensions: Vec<_> = self
            .extensions
            .iter()
            .map(|name| format!(".{name}"))
            .collect();
        extensions.join(", ")
    }
}

/// The types in the order of their names. The descriptions are from Kogu, and the rare
/// types are from the crate `mime_guess`.
static ENTRIES: LazyLock<BTreeMap<String, Entry>> = LazyLock::new(|| {
    let lists = [
        known::TEXT,
        known::IMAGES,
        known::MEDIA,
        known::MESSAGES,
        known::DATA,
        known::PROGRAMS,
        known::DOCUMENTS,
    ];
    let known = lists
        .into_iter()
        .flatten()
        .map(|(name, extensions, description)| {
            let entry = Entry {
                extensions: extensions.split_whitespace().collect(),
                description,
            };
            ((*name).to_owned(), entry)
        });
    let mut entries: BTreeMap<_, _> = known.collect();
    let extensions = mime_guess::get_mime_extensions_str("*/*").unwrap_or_default();
    for extension in extensions {
        for name in mime_guess::from_ext(extension).iter_raw() {
            let entry = entries.entry(name.to_ascii_lowercase()).or_default();
            if !entry.extensions.contains(extension) {
                entry.extensions.push(extension);
            }
        }
    }
    entries
});

/// Returns all types in the order of their names.
pub fn entries() -> impl Iterator<Item = (&'static str, &'static Entry)> {
    ENTRIES.iter().map(|(name, entry)| (name.as_str(), entry))
}

/// Returns the type with a lowercase name.
pub fn find(name: &str) -> Option<&'static Entry> {
    ENTRIES.get(name)
}

/// Returns whether the registry of the IANA contains a type of a standard. `None` means
/// that nobody compared the type with the registry.
pub fn is_registered(name: &str) -> Option<bool> {
    /// Usual types without a source for their registration.
    const UNVERIFIED: &[&str] = &["application/protobuf"];
    let entry = find(name).filter(|entry| !entry.description.is_empty())?;
    let is_verified = !UNVERIFIED.contains(&name);
    is_verified.then(|| !entry.description.ends_with(NOT_REGISTERED))
}

/// Returns the types for a lowercase extension. The usual types are first.
pub fn with_extension(extension: &str) -> Vec<(&'static str, &'static Entry)> {
    let mut found: Vec<_> = entries()
        .filter(|(_, entry)| entry.extensions.contains(&extension))
        .collect();
    found.sort_by_key(|(name, entry)| {
        let place = entry.extensions.iter().position(|name| *name == extension);
        // An alias and an obsolete name are less usual than the registered name.
        let is_alias = [
            "an alias of application/xml",
            "an obsolete name",
            NOT_REGISTERED,
        ]
        .iter()
        .any(|ending| entry.description.ends_with(ending));
        // TypeScript is more usual for developers than a part of a video.
        let is_video = name.starts_with("video/mp2t");
        (entry.description.is_empty(), is_video, is_alias, place)
    });
    found
}

/// Returns whether a compression makes the content of a type smaller.
pub fn compressible(name: &str) -> Compressible {
    /// Binary contents without an own compression, and texts outside `text/`.
    const YES: &[&str] = &[
        "application/ecmascript",
        "application/graphql",
        "application/javascript",
        "application/json",
        "application/json-seq",
        "application/json5",
        "application/jsonl",
        "application/postscript",
        "application/rtf",
        "application/sql",
        "application/toml",
        "application/typescript",
        "application/vnd.apple.mpegurl",
        "application/vnd.ms-fontobject",
        "application/vnd.sqlite3",
        "application/wasm",
        "application/x-httpd-php",
        "application/x-ndjson",
        "application/x-pem-file",
        "application/x-sh",
        "application/x-tar",
        "application/x-www-form-urlencoded",
        "application/xml",
        "application/xml-dtd",
        "application/yaml",
        "font/collection",
        "font/otf",
        "font/ttf",
        "image/bmp",
        "image/vnd.adobe.photoshop",
        "image/vnd.microsoft.icon",
        "image/x-icon",
        "message/rfc822",
        "model/obj",
        "model/stl",
    ];
    const NO: &[&str] = &[
        "application/gzip",
        "application/java-archive",
        "application/pdf",
        "application/vnd.android.package-archive",
        "application/vnd.apache.parquet",
        "application/vnd.rar",
        "application/x-7z-compressed",
        "application/x-apple-diskimage",
        "application/x-brotli",
        "application/x-bzip2",
        "application/x-xz",
        "application/zip",
        "application/zstd",
        "font/woff",
        "font/woff2",
    ];
    /// The documents of offices are ZIP archives.
    const ARCHIVES: [&str; 2] = [
        "application/vnd.oasis.opendocument.",
        "application/vnd.openxmlformats-officedocument.",
    ];
    /// Audio without a compression.
    const PLAIN_AUDIO: [&str; 3] = ["audio/aiff", "audio/midi", "audio/wav"];
    let ends = |endings: &[&str]| endings.iter().any(|ending| name.ends_with(ending));
    let starts = |starts: &[&str]| starts.iter().any(|start| name.starts_with(start));
    if YES.contains(&name) || starts(&["text/"]) || ends(&["+json", "+xml", "+yaml"]) {
        Compressible::Yes
    } else if NO.contains(&name) || starts(&ARCHIVES) || ends(&["+zip", "+gzip", "+zstd"]) {
        Compressible::No
    } else if PLAIN_AUDIO.contains(&name) || !starts(&["image/", "audio/", "video/"]) {
        Compressible::Unknown
    } else if find(name).is_some_and(|entry| !entry.description.is_empty()) {
        Compressible::No
    } else {
        Compressible::Unknown
    }
}
