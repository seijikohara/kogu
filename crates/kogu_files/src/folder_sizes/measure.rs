//! Adds the sizes of the files below a folder.

use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    os::unix::fs::MetadataExt as _,
    path::{Path, PathBuf},
};

use kogu_tool::{Control, Problem};

use crate::{
    disk::{self, Identity},
    walk::{Entry, Skipped, walk},
};

/// The number of files of a folder that have an own item. The tool shows fewer.
const FILES_KEPT: usize = 64;
/// The longest list before the function removes the smaller files.
const FILES_LIMIT: usize = 4 * FILES_KEPT;

/// An amount of files and their sizes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Kind {
    /// The number of files.
    pub files: usize,
    /// The size of the content, in bytes.
    pub size: u64,
    /// The space on the disk, in bytes.
    pub used: u64,
}

impl Kind {
    /// Adds an amount.
    pub fn add(&mut self, other: Self) {
        self.files += other.files;
        self.size = self.size.saturating_add(other.size);
        self.used = self.used.saturating_add(other.used);
    }
}

/// A file or a folder.
#[derive(Clone, Debug)]
pub struct Item {
    /// The complete path.
    pub path: PathBuf,
    /// The name.
    pub name: String,
    /// The sum of the files. A folder contains its own space on the disk.
    pub sum: Kind,
    /// Whether the Finder hides the item.
    pub is_hidden: bool,
    /// The folder below the measured one with the same path.
    pub folder: Option<usize>,
}

/// A folder.
#[derive(Debug, Default)]
pub struct Folder {
    /// The files and the folders inside. Only the largest files have an item.
    pub items: Vec<Item>,
    /// The sum of the visible files without an item.
    pub other: Kind,
    /// The sum of the hidden files without an item.
    pub other_hidden: Kind,
    /// The complete sum.
    pub sum: Kind,
    files: Vec<Item>,
    /// The folder and the item that contain the folder.
    parent: Option<(usize, usize)>,
}

impl Folder {
    fn add_file(&mut self, item: Item) {
        self.files.push(item);
        if self.files.len() > FILES_LIMIT {
            self.remove_small_files();
        }
    }

    fn remove_small_files(&mut self) {
        self.files.sort_by_key(|item| Reverse(item.sum.used));
        for item in self.files.drain(FILES_KEPT.min(self.files.len())..) {
            if item.is_hidden {
                self.other_hidden.add(item.sum);
            } else {
                self.other.add(item.sum);
            }
        }
    }
}

/// Where the walk adds the size of an entry.
#[derive(Clone, Copy, Debug)]
struct Place {
    folder: usize,
    level: usize,
    /// The item that contains all deeper levels.
    item: Option<usize>,
}

/// The sizes below a folder.
#[derive(Debug, Default)]
pub struct Measured {
    /// The folders down to the requested level. The first one is the measured folder.
    pub folders: Vec<Folder>,
    /// The files with the same extension. The key is lowercase and contains no dot.
    pub kinds: HashMap<String, Kind>,
    /// The number of folders below the measured one.
    pub folder_count: usize,
    /// The number of further names of the same files.
    pub links: usize,
    /// The entries without a size.
    pub skipped: Skipped,
}

/// Measures a folder. A folder at the level `depth` contains the sizes of all levels
/// below it. The path must have no symbolic link.
///
/// # Errors
///
/// Returns a problem if the folder is not readable, or if the user cancels the tool.
pub fn measure(root: &Path, depth: usize, control: &Control) -> Result<Measured, Problem> {
    let mut folders = vec![Folder::default()];
    let mut kinds: HashMap<String, Kind> = HashMap::new();
    let mut linked = HashSet::new();
    let mut folder_count = 0;
    let mut links = 0;
    let mut skipped = Skipped::default();
    let mut visit = |entry: &Entry, place: Place| {
        let metadata = &entry.metadata;
        let is_file = metadata.is_file();
        if is_file && metadata.nlink() > 1 && !linked.insert(Identity::new(metadata)) {
            links += 1;
            return None;
        }
        let is_folder = metadata.is_dir();
        let sum = Kind {
            files: usize::from(is_file),
            // The length of a folder is not a size of a content.
            size: if is_folder { 0 } else { metadata.len() },
            used: disk::used(metadata),
        };
        folder_count += usize::from(is_folder);
        if is_file {
            kinds.entry(extension(&entry.path)).or_default().add(sum);
        }
        if let Some(item) = place.item {
            folders[place.folder].items[item].sum.add(sum);
            return Some(place);
        }
        let mut item = Item {
            path: entry.path.clone(),
            name: entry.name(),
            sum,
            is_hidden: entry.is_hidden(),
            folder: None,
        };
        if !is_folder {
            folders[place.folder].add_file(item);
            return None;
        }
        let position = folders[place.folder].items.len();
        let level = place.level + 1;
        let next = if level < depth {
            item.folder = Some(folders.len());
            folders.push(Folder {
                parent: Some((place.folder, position)),
                ..Folder::default()
            });
            Place {
                folder: folders.len() - 1,
                level,
                item: None,
            }
        } else {
            Place {
                item: Some(position),
                ..place
            }
        };
        folders[place.folder].items.push(item);
        Some(next)
    };
    let start = Place {
        folder: 0,
        level: 0,
        item: None,
    };
    walk(root, start, &mut skipped, control, &mut visit)?;
    add_levels(&mut folders);
    Ok(Measured {
        folders,
        kinds,
        folder_count,
        links,
        skipped,
    })
}

/// Adds the sum of each folder to the folder above it. A folder always has a higher
/// index than the folder above it.
fn add_levels(folders: &mut [Folder]) {
    for index in (0..folders.len()).rev() {
        let folder = &mut folders[index];
        folder.remove_small_files();
        folder.items.append(&mut folder.files);
        let mut sum = folder.other;
        sum.add(folder.other_hidden);
        for item in &folder.items {
            sum.add(item.sum);
        }
        folder.sum = sum;
        if let Some((above, position)) = folder.parent {
            folders[above].items[position].sum.add(sum);
        }
    }
}

/// Returns the lowercase extension of a file, or an empty text.
fn extension(path: &Path) -> String {
    path.extension()
        .map(|extension| extension.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}
