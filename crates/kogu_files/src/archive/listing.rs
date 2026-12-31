//! The list of the entries in an archive.

use std::path::Path;

use kogu_tool::{Problem, format};

/// The highest number of entries in the result.
pub const ENTRIES_LIMIT: usize = 100_000;
/// The highest sum of the lengths of the paths, in bytes.
const PATHS_LIMIT: usize = 50_000_000;

/// The number of characters of a name in the window. macOS has a limit of 255.
const NAME_SHOWN: usize = 300;

/// What an entry is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A folder.
    Folder,
    /// A file.
    File,
    /// A symbolic link. The target is `None` if the tool cannot read it.
    Link(Option<String>),
    /// Another name of an earlier entry.
    HardLink(String),
    /// A device or a named pipe.
    Special,
}

/// An entry of an archive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The path as the archive contains it.
    pub path: String,
    /// What the entry is.
    pub kind: Kind,
    /// The size of the content, in bytes.
    pub size: u64,
    /// The size in the archive, in bytes. `None` if the archive compresses several files
    /// together.
    pub packed: Option<u64>,
    /// Whether the content needs a password.
    pub is_encrypted: bool,
    /// Whether the user can run the file.
    pub is_executable: bool,
}

/// The entries of an archive.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    /// The name of the format, such as `tar with gzip`.
    pub format: &'static str,
    /// The entries in the order of the archive.
    pub entries: Vec<Entry>,
    /// The encoding of the names if it is not UTF-8.
    pub encoding: Option<&'static str>,
    /// Whether two entries have the same path.
    pub has_equal_paths: bool,
    /// The reason why the list is not complete.
    pub end: Option<End>,
    paths: usize,
}

/// The reason why the list of the entries is not complete.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// The archive has more entries than the tool shows.
    Limit,
    /// The content is larger than the tool decompresses.
    Size,
    /// The archive is damaged.
    Damage,
}

impl Listing {
    /// Creates a list without entries.
    pub fn new(format: &'static str) -> Self {
        Self {
            format,
            ..Self::default()
        }
    }

    /// Adds an entry, and returns whether the list accepts another one.
    pub fn add(&mut self, entry: Entry) -> bool {
        self.paths += entry.path.len();
        if self.entries.len() >= ENTRIES_LIMIT || self.paths > PATHS_LIMIT {
            self.end = Some(End::Limit);
            return false;
        }
        self.entries.push(entry);
        true
    }
}

/// Returns the start of a long name for the window.
pub fn shorten(name: &str) -> String {
    match name.char_indices().nth(NAME_SHOWN) {
        Some((end, _)) => format!("{}…", &name[..end]),
        None => name.to_owned(),
    }
}

/// Creates the problem for an archive without a readable list.
pub fn damaged(path: &Path) -> Problem {
    let name = format::file_name(path);
    Problem::new(format!("{name} is damaged or not complete.")).hint("Copy the archive again.")
}

/// Returns whether a file with the mode or with the name is a program.
pub fn is_executable(path: &str, mode: Option<u32>) -> bool {
    const EXTENSIONS: &[&str] = &[
        "bat", "cmd", "com", "command", "exe", "msi", "pkg", "ps1", "scr", "vbs",
    ];
    let extension = Path::new(path).extension();
    mode.is_some_and(|mode| mode & 0o111 != 0)
        || extension.is_some_and(|extension| {
            EXTENSIONS
                .iter()
                .any(|other| extension.eq_ignore_ascii_case(other))
        })
}

/// Returns whether a path leads out of the folder of the archive, or could do so for
/// some programs.
pub fn leads_out(path: &str) -> bool {
    is_absolute(path) || path.split(['/', '\\']).any(|part| part == "..")
}

/// Returns whether a link in the folder of `path` points out of the folder of the
/// archive.
pub fn points_out(path: &str, target: &str) -> bool {
    if is_absolute(target) {
        return true;
    }
    let is_folder = |part: &&str| !part.is_empty() && *part != ".";
    let mut level = path.split('/').filter(is_folder).count().saturating_sub(1);
    for part in target.split(['/', '\\']).filter(is_folder) {
        if part != ".." {
            level += 1;
        } else if level == 0 {
            return true;
        } else {
            level -= 1;
        }
    }
    false
}

fn is_absolute(path: &str) -> bool {
    let has_drive = matches!(path.as_bytes(), [drive, b':', ..] if drive.is_ascii_alphabetic());
    path.starts_with(['/', '\\']) || has_drive
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_can_lead_out() {
        for path in [
            "../a",
            "a/../../b",
            "/a",
            "C:\\a",
            "a\\..\\b",
            "\\\\server\\a",
        ] {
            assert!(leads_out(path), "{path}");
        }
        for path in ["a", "a/b", "a..b/c", "...", "./a"] {
            assert!(!leads_out(path), "{path}");
        }
    }

    #[test]
    fn a_link_can_point_out() {
        assert!(!points_out("a/b/link", "../../c"));
        assert!(points_out("a/b/link", "../../../c"));
        assert!(points_out("a/link", "b/../../../c"));
        assert!(points_out("link", "/c") && points_out("link", ".."));
        assert!(!points_out("./link", "c/./d"));
        assert!(points_out("./link", "../c"));
    }

    #[test]
    fn a_program_has_a_mode_or_an_extension() {
        assert!(is_executable("a", Some(0o755)) && is_executable("a.EXE", None));
        assert!(!is_executable("a.txt", Some(0o644)));
    }
}
