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

/// `UF_IMMUTABLE`, `UF_APPEND`, `SF_IMMUTABLE`, and `SF_APPEND` of `sys/stat.h`. The
/// Finder calls such a file locked.
pub(super) const LOCKED: u32 = 0x2 | 0x4 | 0x0002_0000 | 0x0004_0000;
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
    /// on another volume and a locked file have no clone, so the app reads the file itself.
    pub fn new(file: &Arc<File>, metadata: &Metadata, temporary: &Path) -> Self {
        // A clone of a locked file is also locked, and the app could not remove its name.
        let is_locked = metadata.st_flags() & LOCKED != 0;
        let clone = (!is_locked).then(|| clone(file, temporary).ok()).flatten();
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
        disk::open(path).inspect_err(|_| {
            let _ = fs::remove_file(path);
        })
    })?;
    let ((file, metadata), path) = clone.into_parts();
    path.close()?;
    Ok((file, metadata.len()))
}
