//! Reads the hash that a user expects, and the lines of a checksum file.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use unicode_normalization::UnicodeNormalization as _;

use super::method::Method;

/// One line of a checksum file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The method. `None` if the line contains only the hash.
    pub method: Option<Method>,
    /// The lowercase hexadecimal digits.
    pub hash: String,
    /// The path of the file. Empty if the line contains only the hash.
    pub name: String,
}

impl Entry {
    /// Returns the methods that the hash can have.
    pub fn methods(&self) -> Vec<Method> {
        match self.method {
            Some(method) => vec![method],
            None => Method::with_digits(self.hash.len()),
        }
    }

    /// Reads one line in one of these forms:
    ///
    /// - `<hash>  <name>` or `<hash> *<name>`, from `shasum`, `sha256sum`, and `b3sum`.
    ///   A backslash before the hash means that the name contains `\\` or `\n`.
    /// - `SHA256 (<name>) = <hash>`, from the programs of BSD and from `shasum --tag`.
    ///   `shasum` writes a backslash before the line for the same names.
    /// - `SHA2-256(<name>)= <hash>`, from `openssl dgst`.
    /// - `<hash>`.
    pub fn read(line: &str) -> Option<Self> {
        let line = line.trim_start_matches('\u{feff}').trim();
        Self::read_tagged(line).or_else(|| Self::read_plain(line))
    }

    fn read_tagged(line: &str) -> Option<Self> {
        let (line, is_escaped) = without_mark(line);
        let (head, hash) = line.rsplit_once('=')?;
        let (method, name) = head.trim_end().strip_suffix(')')?.split_once('(')?;
        let method = Method::from_name(method)?;
        let hash = digits(hash.trim())?;
        (hash.len() == method.digits()).then(|| Self {
            method: Some(method),
            hash,
            name: file_name(name, is_escaped),
        })
    }

    fn read_plain(line: &str) -> Option<Self> {
        let (line, is_escaped) = without_mark(line);
        let (hash, name) = line.split_once([' ', '\t']).unwrap_or((line, ""));
        let hash = digits(hash).filter(|hash| !Method::with_digits(hash.len()).is_empty())?;
        let name = name.strip_prefix([' ', '*']).unwrap_or(name);
        Some(Self {
            method: None,
            hash,
            name: file_name(name, is_escaped),
        })
    }
}

/// Returns the lowercase form of a text that contains only hexadecimal digits.
fn digits(text: &str) -> Option<String> {
    let is_hash = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_hexdigit());
    is_hash.then(|| text.to_ascii_lowercase())
}

/// Returns a line as `shasum` writes it.
pub fn line(hash: &str, name: &str) -> String {
    if !name.contains(['\\', '\n', '\r']) {
        return format!("{hash}  {name}\n");
    }
    let name = name.replace('\\', "\\\\");
    let name = name.replace('\n', "\\n").replace('\r', "\\r");
    format!("\\{hash}  {name}\n")
}

/// Returns the line without the backslash at its start, and tells if the line had it.
fn without_mark(line: &str) -> (&str, bool) {
    let unescaped = line.strip_prefix('\\');
    (unescaped.unwrap_or(line), unescaped.is_some())
}

fn file_name(name: &str, is_escaped: bool) -> String {
    if is_escaped {
        unescape(name)
    } else {
        name.to_owned()
    }
}

/// Returns a path with composed characters. The file system of macOS treats a composed and
/// a decomposed name as the same name, and programs write both forms.
fn composed(path: &Path) -> PathBuf {
    PathBuf::from(path.to_string_lossy().nfc().collect::<String>())
}

/// Returns the last part of a path, or an empty text.
fn last_part(path: &Path) -> String {
    let last = path.file_name();
    last.map_or_else(String::new, |last| last.to_string_lossy().into_owned())
}

fn unescape(name: &str) -> String {
    let mut text = String::with_capacity(name.len());
    let mut characters = name.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            text.push(character);
            continue;
        }
        match characters.next() {
            Some('n') => text.push('\n'),
            Some('r') => text.push('\r'),
            Some(other) => text.push(other),
            None => text.push('\\'),
        }
    }
    text
}

/// The hash that a user expects for one value.
#[derive(Debug, PartialEq, Eq)]
pub enum Expected {
    /// A hash, and the methods that it can have.
    Hash(Vec<Method>, String),
    /// The number of digits belongs to no method.
    WrongLength(usize),
    /// The text contains other characters than hexadecimal digits.
    NoHash,
}

impl Expected {
    /// Reads a line of a checksum file, a hash with a prefix such as `sha256:`, or digits
    /// with spaces or colons.
    pub fn read(text: &str) -> Self {
        let text = text.trim();
        let (method, rest) = match text.split_once(':') {
            Some((name, rest)) if let Some(method) = Method::from_name(name) => {
                (Some(method), rest)
            }
            _ => (None, text),
        };
        let is_digit = |character: &char| !character.is_whitespace() && *character != ':';
        let joined = digits(&rest.chars().filter(is_digit).collect::<String>());
        let methods = |length| match method {
            Some(method) if method.digits() == length => vec![method],
            Some(_) => Vec::new(),
            None => Method::with_digits(length),
        };
        if let Some(hash) = &joined
            && let methods = methods(hash.len())
            && !methods.is_empty()
        {
            return Self::Hash(methods, hash.clone());
        }
        if let Some(entry) = Entry::read(text) {
            return Self::Hash(entry.methods(), entry.hash);
        }
        joined.map_or(Self::NoHash, |hash| Self::WrongLength(hash.len()))
    }
}

/// The content of a checksum file.
#[derive(Debug, Default)]
pub struct Sums {
    pub entries: Vec<Entry>,
    /// The number of lines without a hash. Comments and empty lines do not count.
    pub unknown_lines: usize,
    /// The path of each entry with composed characters.
    paths: Vec<PathBuf>,
    /// The positions of the entries for the last part of each path in `paths`.
    by_name: HashMap<String, Vec<usize>>,
}

impl Sums {
    pub fn read(text: &str) -> Self {
        let mut sums = Self::default();
        for line in text.lines() {
            if let Some(entry) = Entry::read(line) {
                let path = composed(Path::new(&entry.name));
                let positions = sums.by_name.entry(last_part(&path)).or_default();
                positions.push(sums.entries.len());
                sums.paths.push(path);
                sums.entries.push(entry);
            } else if !line.trim().is_empty() && !line.starts_with(['#', ';']) {
                sums.unknown_lines += 1;
            }
        }
        sums
    }

    /// Returns the positions of the entries for a file. The entry with the longest path
    /// that is an end of the path of the file wins. Several entries can have the same path
    /// and different methods. An entry without a name belongs to the only file.
    pub fn find(&self, path: &Path, is_only_file: bool) -> Vec<usize> {
        let path = composed(path);
        let named = self
            .by_name
            .get(&last_part(&path))
            .filter(|_| path.file_name().is_some());
        let mut length = 0;
        let mut found = Vec::new();
        for &position in named.into_iter().flatten() {
            let name = &self.paths[position];
            let name = name.strip_prefix(".").unwrap_or(name);
            let parts = name.components().count();
            if !path.ends_with(name) || parts < length {
                continue;
            }
            if parts > length {
                found.clear();
                length = parts;
            }
            found.push(position);
        }
        if found.is_empty() && is_only_file {
            found.extend(self.by_name.get("").into_iter().flatten());
        }
        found
    }
}
