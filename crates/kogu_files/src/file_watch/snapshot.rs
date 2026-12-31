//! The known state of a folder.
//!
//! macOS reports only that something happened at a path, and it combines several
//! changes. The watch therefore compares the present files with the known ones.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs::{self, Metadata},
    io,
    ops::Bound,
    path::{Path, PathBuf},
    time::SystemTime,
};

use globset::GlobSet;
use kogu_tool::{Control, Problem, format};

use crate::{
    disk::{Identity, Stamp},
    walk::{Skipped, walk},
};

/// The highest number of files and folders that a watch remembers. They need about
/// 150 MB.
const LIMIT: usize = 500_000;

/// What happened to a file or to a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The entry is new.
    Created,
    /// The entry has another content.
    Changed {
        /// The size before the change, in bytes.
        earlier: u64,
    },
    /// The entry has another path.
    Renamed {
        /// The path before the change.
        earlier: PathBuf,
    },
    /// The entry does not exist any more.
    Deleted,
}

/// A change in the folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// What happened.
    pub kind: Kind,
    /// The complete path. A renamed entry has its new path.
    pub path: PathBuf,
    /// Whether the entry is a folder.
    pub is_folder: bool,
    /// The size of the content, in bytes. A deleted file has its last known size.
    pub size: u64,
    /// The time of the last change of the content.
    pub modified: Option<SystemTime>,
}

impl Change {
    fn new(kind: Kind, path: PathBuf, seen: &Seen) -> Self {
        Self {
            kind,
            path,
            is_folder: seen.is_folder,
            size: seen.stamp.size(),
            modified: seen.modified,
        }
    }

    /// Returns the change as a phrase with paths in the folder `root`.
    pub fn title(&self, root: &Path) -> String {
        let short = |path: &Path| {
            path.strip_prefix(root)
                .unwrap_or(path)
                .display()
                .to_string()
        };
        let path = short(&self.path);
        match &self.kind {
            Kind::Created => format!("Created {path}"),
            Kind::Changed { .. } => format!("Changed {path}"),
            Kind::Renamed { earlier } => format!("Renamed {} to {path}", short(earlier)),
            Kind::Deleted => format!("Deleted {path}"),
        }
    }
}

/// The last known state of an entry.
#[derive(Clone, Debug)]
struct Seen {
    identity: Identity,
    stamp: Stamp,
    modified: Option<SystemTime>,
    is_folder: bool,
}

impl Seen {
    fn new(metadata: &Metadata) -> Self {
        Self {
            identity: Identity::new(metadata),
            stamp: Stamp::new(metadata),
            modified: metadata.modified().ok(),
            is_folder: metadata.is_dir(),
        }
    }
}

/// An entry that is not at its path any more, and the entries below it.
struct Gone {
    path: PathBuf,
    seen: Seen,
    below: Vec<(PathBuf, Seen)>,
    /// Whether another entry has the path now.
    is_replaced: bool,
}

/// The entries that are not at their path any more. Several names of one file have the
/// same identity.
type AllGone = HashMap<Identity, Vec<Gone>>;

/// Removes and returns an entry with the identity.
fn take_one(gone: &mut AllGone, identity: Identity) -> Option<Gone> {
    let entries = gone.get_mut(&identity)?;
    let entry = entries.pop();
    if entries.is_empty() {
        gone.remove(&identity);
    }
    entry
}

/// The known state of a folder.
#[derive(Debug)]
pub struct Snapshot {
    root: PathBuf,
    ignores: GlobSet,
    /// The entries below the folder. The entries of a folder directly follow it.
    entries: BTreeMap<PathBuf, Seen>,
}

impl Snapshot {
    /// Reads the present state. The path must have no symbolic link.
    ///
    /// # Errors
    ///
    /// Returns a problem if the folder is not readable or too large, or if the user
    /// cancels the tool.
    pub fn new(root: &Path, ignores: GlobSet, control: &Control) -> Result<Self, Problem> {
        let mut snapshot = Self {
            root: root.to_path_buf(),
            ignores,
            entries: BTreeMap::new(),
        };
        snapshot.entries = snapshot.read(root, control)?.into_iter().collect();
        if snapshot.entries.len() > LIMIT {
            let limit = format::number(LIMIT as u64);
            return Err(Problem::new(format!(
                "The folder contains more than {limit} files and folders."
            ))
            .hint("Choose a smaller folder, or ignore some names."));
        }
        Ok(snapshot)
    }

    /// Returns whether the watched folder still exists.
    pub fn has_root(&self) -> bool {
        self.root.is_dir()
    }

    /// Returns the entries below a folder, up to the limit.
    fn read(&self, folder: &Path, control: &Control) -> Result<Vec<(PathBuf, Seen)>, Problem> {
        let mut entries = Vec::new();
        let mut skipped = Skipped::default();
        walk(folder, (), &mut skipped, control, &mut |entry, ()| {
            if self.is_ignored(&entry.path) || entries.len() > LIMIT {
                return None;
            }
            entries.push((entry.path.clone(), Seen::new(&entry.metadata)));
            Some(())
        })?;
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(entries)
    }

    fn is_ignored(&self, path: &Path) -> bool {
        let path = path.strip_prefix(&self.root).unwrap_or(path);
        path.iter().any(|name| self.ignores.is_match(name))
    }

    /// Compares all entries with the known state.
    ///
    /// # Errors
    ///
    /// Returns a problem if the folder is not readable, or if the user cancels the tool.
    pub fn settle_all(&mut self, control: &Control) -> Result<Vec<Change>, Problem> {
        let present = self.read(&self.root, control)?;
        let mut paths: BTreeSet<_> = self.entries.keys().cloned().collect();
        paths.extend(present.into_iter().map(|(path, _)| path));
        Ok(self.settle(paths))
    }

    /// Compares the entries at the paths with the known state, and returns the changes.
    /// The deleted entries are at the end.
    pub fn settle(&mut self, mut paths: BTreeSet<PathBuf>) -> Vec<Change> {
        paths.retain(|path| {
            *path != self.root && path.starts_with(&self.root) && !self.is_ignored(path)
        });
        let mut gone = self.take_gone(&paths);
        let mut created = Vec::new();
        let mut renamed = Vec::new();
        for path in &paths {
            if self.entries.contains_key(path) {
                continue;
            }
            let Ok(metadata) = fs::symlink_metadata(path) else {
                continue;
            };
            if has_other_spelling(path, &metadata) {
                continue;
            }
            self.add(
                path,
                Seen::new(&metadata),
                &mut gone,
                &mut created,
                &mut renamed,
            );
        }
        let mut changes = self.changed(&paths);
        let gone: Vec<_> = gone.into_values().flatten().collect();
        let replaced = gone.iter().filter(|gone| gone.is_replaced);
        let replaced: HashMap<_, _> = replaced
            .map(|gone| (gone.path.as_path(), gone.seen.stamp.size()))
            .collect();
        for change in &mut created {
            if let Some(&earlier) = replaced.get(change.path.as_path()) {
                change.kind = Kind::Changed { earlier };
            }
        }
        changes.append(&mut created);
        changes.sort_by(|a, b| a.path.cmp(&b.path));
        changes.append(&mut renamed);
        let mut deleted: Vec<_> = gone
            .into_iter()
            .filter(|gone| !gone.is_replaced)
            .map(|gone| Change::new(Kind::Deleted, gone.path, &gone.seen))
            .collect();
        deleted.sort_by(|a, b| a.path.cmp(&b.path));
        changes.append(&mut deleted);
        changes
    }

    /// Removes the known entries that are not at their path any more.
    fn take_gone(&mut self, paths: &BTreeSet<PathBuf>) -> AllGone {
        let mut gone = HashMap::new();
        for path in paths {
            let Some(seen) = self.entries.get(path) else {
                continue;
            };
            let identity = seen.identity;
            let is_replaced = match fs::symlink_metadata(path) {
                Ok(metadata) if Identity::new(&metadata) != identity => true,
                Ok(metadata) if has_other_spelling(path, &metadata) => false,
                Err(error) if is_missing(&error) => false,
                _ => continue,
            };
            if let Some((seen, below)) = self.take(path) {
                let entry = Gone {
                    path: path.clone(),
                    seen,
                    below,
                    is_replaced,
                };
                gone.entry(identity).or_insert_with(Vec::new).push(entry);
            }
        }
        gone
    }

    /// Removes an entry and all entries below it.
    fn take(&mut self, path: &Path) -> Option<(Seen, Vec<(PathBuf, Seen)>)> {
        let seen = self.entries.remove(path)?;
        let after = (Bound::Excluded(path.to_path_buf()), Bound::Unbounded);
        let below = self.entries.range(after).map(|(other, _)| other);
        let below = below.take_while(|other| other.starts_with(path));
        let below: Vec<_> = below.cloned().collect();
        let below = below
            .into_iter()
            .filter_map(|path| self.entries.remove_entry(&path));
        Some((seen, below.collect()))
    }

    /// Adds an entry at a new path, and the entries below it.
    fn add(
        &mut self,
        path: &Path,
        seen: Seen,
        gone: &mut AllGone,
        created: &mut Vec<Change>,
        renamed: &mut Vec<Change>,
    ) {
        if let Some(earlier) = take_one(gone, seen.identity) {
            for (other, seen) in earlier.below {
                if let Ok(rest) = other.strip_prefix(&earlier.path) {
                    self.entries.insert(path.join(rest), seen);
                }
            }
            let kind = Kind::Renamed {
                earlier: earlier.path,
            };
            renamed.push(Change::new(kind, path.to_path_buf(), &seen));
            self.entries.insert(path.to_path_buf(), seen);
            return;
        }
        created.push(Change::new(Kind::Created, path.to_path_buf(), &seen));
        let is_folder = seen.is_folder;
        self.entries.insert(path.to_path_buf(), seen);
        if is_folder {
            // The entries are in the order of the paths, so a folder precedes its content.
            let below = self.read(path, &Control::default()).unwrap_or_default();
            for (path, seen) in below {
                if self.entries.contains_key(&path) {
                    continue;
                }
                if gone.contains_key(&seen.identity) || !seen.is_folder {
                    self.add(&path, seen, gone, created, renamed);
                } else {
                    created.push(Change::new(Kind::Created, path.clone(), &seen));
                    self.entries.insert(path, seen);
                }
            }
        }
    }

    /// Returns the files at the paths with another content.
    fn changed(&mut self, paths: &BTreeSet<PathBuf>) -> Vec<Change> {
        let mut changes = Vec::new();
        for path in paths {
            let Some(seen) = self.entries.get_mut(path) else {
                continue;
            };
            let Ok(metadata) = fs::symlink_metadata(path) else {
                continue;
            };
            let present = Seen::new(&metadata);
            // The time of a folder changes with each entry inside.
            // New permissions and new tags are no change of the content.
            if !present.stamp.has_same_time(&seen.stamp) && !present.is_folder {
                let earlier = seen.stamp.size();
                changes.push(Change::new(
                    Kind::Changed { earlier },
                    path.clone(),
                    &present,
                ));
            }
            *seen = present;
        }
        changes
    }
}

/// Returns whether the name on the disk has other uppercase letters. The usual file
/// system finds an entry with each spelling.
fn has_other_spelling(path: &Path, metadata: &Metadata) -> bool {
    if metadata.is_symlink() {
        return false;
    }
    let Ok(real) = fs::canonicalize(path) else {
        return false;
    };
    let name = |path: &Path| {
        path.file_name()
            .map(|name| name.to_string_lossy().into_owned())
    };
    let (Some(real), Some(name)) = (name(&real), name(path)) else {
        return false;
    };
    // A file with several names can have a completely different name here.
    real != name && real.to_lowercase() == name.to_lowercase()
}

fn is_missing(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    )
}
