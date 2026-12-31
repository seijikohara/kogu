//! Finds files with the same content.

use std::{
    collections::{HashMap, HashSet},
    ffi::OsStr,
    fs::{self, File},
    io::{self, Read},
    os::unix::fs::MetadataExt as _,
    path::{Path, PathBuf},
    time::SystemTime,
};

use blake3::{Hash, Hasher};
use kogu_tool::{Control, Problem, Progress, format, is_cloud_only};

use crate::{
    disk::{self, Identity},
    walk::{Entry, Skipped, walk},
};

/// The start of a file that the search compares before it reads complete files, in bytes.
const HEAD: u64 = 16 * 1024;
/// The number of bytes in the memory while the tool reads a file.
pub const BUFFER: usize = 256 * 1024;
/// The folder with the data of a Git repository.
const GIT: &str = ".git";
/// The extensions of folders that the Finder shows as one file. An app must not lose a
/// file inside, even if another app has the same one. macOS knows only the types of the
/// installed apps, so the list completes its answer.
const PACKAGES: &[&str] = &[
    "aplibrary",
    "app",
    "appex",
    "backupbundle",
    "band",
    "bundle",
    "component",
    "download",
    "dsym",
    "epub",
    "fcpbundle",
    "framework",
    "imovielibrary",
    "kext",
    "key",
    "logicx",
    "mdimporter",
    "mlpackage",
    "musiclibrary",
    "numbers",
    "pages",
    "photolibrary",
    "photoslibrary",
    "pkg",
    "playground",
    "plugin",
    "prefpane",
    "pvm",
    "qlgenerator",
    "rtfd",
    "saver",
    "scptd",
    "scriv",
    "sparsebundle",
    "theater",
    "tvlibrary",
    "utm",
    "vmwarevm",
    "vst",
    "vst3",
    "wdgt",
    "workflow",
    "xcarchive",
    "xcdatamodeld",
    "xcframework",
    "xcodeproj",
    "xcworkspace",
    "xpc",
];

/// A file that the search compares.
#[derive(Clone, Debug)]
pub struct Candidate {
    /// The complete path.
    pub path: PathBuf,
    /// The size of the content, in bytes.
    pub size: u64,
    /// The space on the disk, in bytes.
    pub used: u64,
    /// The number of names of the file.
    pub names: u64,
    /// The time of the last change.
    pub modified: SystemTime,
    /// The time of the creation.
    pub created: SystemTime,
    /// The identity of the content.
    pub identity: Identity,
    /// Why the result does not select the file.
    pub protection: Option<Protection>,
}

/// The folders that decide which files the result never selects.
#[derive(Debug, Default)]
pub struct Places {
    /// The folders of macOS and of the apps.
    pub protected: Vec<PathBuf>,
    /// The folders with documents of the user inside a protected folder.
    pub documents: Vec<PathBuf>,
}

/// Why an equal file can be necessary at its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protection {
    Repository,
    System,
    Hidden,
}

impl Protection {
    /// Returns the place for the user.
    pub const fn text(self) -> &'static str {
        match self {
            Self::Repository => "in a Git repository",
            Self::System => "in a system folder",
            Self::Hidden => "in a hidden folder",
        }
    }

    /// Returns why the files in a folder can be necessary. The function does not examine
    /// the folders above.
    fn of(folder: &Path, places: &Places) -> Option<Self> {
        let name = folder.file_name().unwrap_or_default();
        if places.protected.iter().any(|place| place == folder) {
            Some(Self::System)
        } else if name.as_encoded_bytes().starts_with(b".") {
            Some(Self::Hidden)
        } else {
            is_repository(folder).then_some(Self::Repository)
        }
    }

    /// Returns why the files in a folder can be necessary. The function also examines the
    /// folders above.
    fn around(folder: &Path, places: &Places) -> Option<Self> {
        let mut has_documents = false;
        folder.ancestors().find_map(|folder| {
            has_documents |= places.documents.iter().any(|place| place == folder);
            Self::of(folder, places).filter(|reason| !has_documents || *reason != Self::System)
        })
    }

    /// Returns the reason for a folder inside a folder with the reason `above`.
    fn below(above: Option<Self>, folder: &Path, places: &Places) -> Option<Self> {
        if places.documents.iter().any(|place| place == folder) {
            Self::around(folder, places)
        } else {
            above.or_else(|| Self::of(folder, places))
        }
    }
}

/// Returns whether a folder contains the data of a Git repository, or the place of the data.
fn is_repository(folder: &Path) -> bool {
    let exists = |name| fs::symlink_metadata(folder.join(name)).is_ok();
    // A repository without a working tree has the data in the folder itself.
    exists(GIT) || exists("HEAD") && exists("objects") && exists("refs")
}

/// Returns whether a folder belongs to one app or to one repository.
fn is_closed(folder: &Path) -> bool {
    if folder.file_name() == Some(OsStr::new(GIT)) {
        return true;
    }
    let Some(extension) = folder.extension() else {
        return false;
    };
    let mut packages = PACKAGES.iter();
    packages.any(|package| extension.eq_ignore_ascii_case(package))
        || kogu_macos::is_package(folder)
}

/// Returns the folders without symbolic links.
///
/// # Errors
///
/// Returns a problem if a path is not a folder, or if it is inside a package.
pub fn roots(paths: &[PathBuf]) -> Result<Vec<PathBuf>, Problem> {
    let mut roots = Vec::new();
    for path in paths {
        let root = disk::folder(path)?;
        // The last one is the outermost folder.
        let closed = root.ancestors().filter(|folder| is_closed(folder)).last();
        if let Some(closed) = closed {
            return Err(Problem::new(format!(
                "{} belongs to {}, and each file inside is necessary.",
                format::file_name(path),
                format::file_name(closed)
            ))
            .hint("Choose another folder.")
            .in_field("source"));
        }
        roots.push(root);
    }
    Ok(roots)
}

/// Visits all files that the search can compare. A path occurs again if a folder is
/// inside another one. The parameter `places` decides which files are protected.
///
/// # Errors
///
/// Returns a problem if a folder is not readable, or if the user cancels the tool.
pub fn visit(
    roots: &[PathBuf],
    includes_hidden: bool,
    places: &Places,
    skipped: &mut Skipped,
    control: &Control,
    add: &mut dyn FnMut(Candidate),
) -> Result<(), Problem> {
    for root in roots {
        let protection = Protection::around(root, places);
        let mut visit = |entry: &Entry, protection: Option<Protection>| {
            let metadata = &entry.metadata;
            if entry.is_hidden() && !includes_hidden {
                return None;
            }
            // Each look into such a folder starts a download. The walk counts the entry.
            if is_cloud_only(metadata) {
                return None;
            }
            if metadata.is_dir() {
                let folder = &entry.path;
                return (!is_closed(folder)).then(|| Protection::below(protection, folder, places));
            }
            if metadata.is_file() {
                add(Candidate {
                    path: entry.path.clone(),
                    size: metadata.len(),
                    used: disk::used(metadata),
                    names: metadata.nlink(),
                    modified: metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                    created: metadata.created().unwrap_or(SystemTime::UNIX_EPOCH),
                    identity: Identity::new(metadata),
                    protection,
                });
            }
            None
        };
        walk(root, protection, skipped, control, &mut visit)?;
    }
    Ok(())
}

/// Returns the groups of files with the same content. A file with several names occurs
/// once.
///
/// # Errors
///
/// Returns a problem if a folder is not readable, or if the user cancels the tool.
pub fn search(
    roots: &[PathBuf],
    minimum: u64,
    includes_hidden: bool,
    places: &Places,
    skipped: &mut Skipped,
    control: &Control,
) -> Result<Vec<Vec<Candidate>>, Problem> {
    let mut known = HashSet::new();
    let mut sizes: HashMap<u64, Vec<Candidate>> = HashMap::new();
    visit(
        roots,
        includes_hidden,
        places,
        skipped,
        control,
        &mut |candidate| {
            if candidate.size >= minimum.max(1) && known.insert(candidate.identity) {
                sizes.entry(candidate.size).or_default().push(candidate);
            }
        },
    )?;
    let same_size: Vec<_> = sizes
        .into_values()
        .filter(|group| group.len() > 1)
        .collect();
    let mut progress = Reading::new(&same_size, HEAD, "Compares the start of the files");
    let same_head = split(same_size, HEAD, skipped, control, &mut progress)?;
    let (mut groups, long): (Vec<_>, Vec<_>) = same_head
        .into_iter()
        .partition(|group| group.iter().all(|file| file.size <= HEAD));
    let mut progress = Reading::new(&long, u64::MAX, "Compares the complete files");
    groups.extend(split(long, u64::MAX, skipped, control, &mut progress)?);
    Ok(groups)
}

/// Divides each group into groups with the same first `limit` bytes. A file without an
/// equal one disappears.
fn split(
    groups: Vec<Vec<Candidate>>,
    limit: u64,
    skipped: &mut Skipped,
    control: &Control,
    progress: &mut Reading,
) -> Result<Vec<Vec<Candidate>>, Problem> {
    let mut result = Vec::new();
    for group in groups {
        let mut hashes: HashMap<Hash, Vec<Candidate>> = HashMap::new();
        for file in group {
            match hash(&file, limit, control, progress) {
                Ok(hash) => hashes.entry(hash).or_default().push(file),
                Err(_) => {
                    control.check()?;
                    // macOS can remove the content from the disk after the walk.
                    let metadata = fs::symlink_metadata(&file.path);
                    if metadata.is_ok_and(|metadata| is_cloud_only(&metadata)) {
                        skipped.cloud += 1;
                    } else {
                        skipped.add_unreadable(&file.path);
                    }
                }
            }
        }
        result.extend(hashes.into_values().filter(|group| group.len() > 1));
    }
    Ok(result)
}

/// Returns the checksum of the first `limit` bytes. A file that changed after the walk
/// is an error.
fn hash(
    candidate: &Candidate,
    limit: u64,
    control: &Control,
    progress: &mut Reading,
) -> io::Result<Hash> {
    let (file, metadata) = disk::open(&candidate.path)?;
    if metadata.len() != candidate.size || Identity::new(&metadata) != candidate.identity {
        return Err(io::Error::other("The file changed"));
    }
    let expected = candidate.size.min(limit);
    let mut hasher = Hasher::new();
    let mut buffer = vec![0; BUFFER.min(usize::try_from(expected).unwrap_or(BUFFER))];
    let mut file: io::Take<File> = file.take(expected);
    let mut length = 0;
    loop {
        if control.is_canceled() {
            return Err(io::Error::other("The user canceled the tool"));
        }
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        length += read as u64;
        progress.add(read as u64, control);
    }
    if length != expected {
        return Err(io::Error::other("The file changed"));
    }
    Ok(hasher.finalize())
}

/// The progress while the search reads files.
struct Reading {
    done: u64,
    total: u64,
    text: &'static str,
}

impl Reading {
    fn new(groups: &[Vec<Candidate>], limit: u64, text: &'static str) -> Self {
        let sizes = groups.iter().flatten().map(|file| file.size.min(limit));
        Self {
            done: 0,
            total: sizes.fold(0, u64::saturating_add),
            text,
        }
    }

    fn add(&mut self, bytes: u64, control: &Control) {
        self.done += bytes;
        control.report(Progress {
            done: self.done,
            total: Some(self.total),
            text: format!(
                "{}, {} of {}",
                self.text,
                format::bytes(self.done),
                format::bytes(self.total)
            ),
        });
    }
}
