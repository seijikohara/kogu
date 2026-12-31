//! The file that contains the unchanged bytes of a document.
//!
//! Another program can change a file while the editor shows it. The app therefore reads a
//! clone. A clone uses no space on the disk until one of both files changes.

use std::{
    fs::{self, File, Metadata},
    io,
    os::{macos::fs::MetadataExt as _, unix::fs::FileExt as _},
    path::Path,
    sync::Arc,
};

use rustix::fs::{CWD, CloneFlags};
use tempfile::Builder;

use crate::disk;

/// `UF_IMMUTABLE` and `UF_APPEND` of `sys/stat.h`. The owner of the file can remove them.
const LOCKED_BY_OWNER: u32 = 0x2 | 0x4;
/// `SF_IMMUTABLE` and `SF_APPEND`. Only an administrator can remove them.
const LOCKED_BY_SYSTEM: u32 = 0x0002_0000 | 0x0004_0000;
/// The flags of a file that nobody can change. The Finder calls such a file locked.
pub(super) const LOCKED: u32 = LOCKED_BY_OWNER | LOCKED_BY_SYSTEM;
/// `SF_NOUNLINK`. The name of the file must stay.
const NAME_STAYS: u32 = 0x0010_0000;
/// The number of bytes that a comparison reads at once.
const BLOCK: usize = 1 << 20;

/// The file that contains the unchanged bytes of a document.
#[derive(Clone, Debug)]
pub(super) struct Base {
    pub file: Arc<File>,
    /// The number of bytes in the file.
    pub length: u64,
    /// Whether the file is a clone without a name, so no other program can change it.
    pub is_clone: bool,
}

impl Base {
    /// Clones a file into the folder `temporary`, and removes the name of the clone. A file
    /// on another volume has no clone, so the app reads the file itself. The same applies to
    /// a file that only an administrator can unlock.
    pub fn new(file: &Arc<File>, metadata: &Metadata, temporary: &Path) -> Self {
        // The clone has the same flags, and the app could not remove its name.
        let would_stay = metadata.st_flags() & (LOCKED_BY_SYSTEM | NAME_STAYS) != 0;
        let clone = (!would_stay).then(|| clone(file, temporary).ok()).flatten();
        match clone {
            Some((file, length)) => Self {
                file: Arc::new(file),
                length,
                is_clone: true,
            },
            None => Self {
                file: Arc::clone(file),
                length: metadata.len(),
                is_clone: false,
            },
        }
    }

    /// Returns whether another file has the same bytes.
    pub fn is_equal(&self, other: &File) -> io::Result<bool> {
        if other.metadata()?.len() != self.length {
            return Ok(false);
        }
        let (mut left, mut right) = (vec![0; BLOCK], vec![0; BLOCK]);
        let mut position = 0;
        while position < self.length {
            let rest = usize::try_from(self.length - position).unwrap_or(BLOCK);
            let length = rest.min(BLOCK);
            self.file.read_exact_at(&mut left[..length], position)?;
            other.read_exact_at(&mut right[..length], position)?;
            if left[..length] != right[..length] {
                return Ok(false);
            }
            position += length as u64;
        }
        Ok(true)
    }
}

/// Returns a clone without a name, and its length.
fn clone(file: &File, temporary: &Path) -> io::Result<(File, u64)> {
    let clone = Builder::new().prefix(".kogu-").make_in(temporary, |path| {
        rustix::fs::fclonefileat(file, CWD, path, CloneFlags::empty())?;
        open_unlocked(path).inspect_err(|_| {
            // Nobody can remove a locked file.
            if let Ok(metadata) = fs::symlink_metadata(path) {
                let flags = metadata.st_flags() & !LOCKED_BY_OWNER;
                let _ = kogu_macos::set_file_flags_at(path, flags);
            }
            let _ = fs::remove_file(path);
        })
    })?;
    let ((file, metadata), path) = clone.into_parts();
    path.close()?;
    Ok((file, metadata.len()))
}

/// Opens the clone of a file, and removes the lock that it has from the file.
fn open_unlocked(path: &Path) -> io::Result<(File, Metadata)> {
    let (file, metadata) = disk::open(path)?;
    let flags = metadata.st_flags();
    if flags & LOCKED_BY_OWNER != 0 {
        kogu_macos::set_file_flags(&file, flags & !LOCKED_BY_OWNER)?;
    }
    Ok((file, metadata))
}
