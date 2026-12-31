//! Writes a document to the disk.
//!
//! The app writes a temporary file in the same folder, and then renames it. Another
//! program therefore sees the old or the new content, and a failure leaves the old file.

use std::{
    fs::{self, File, Metadata, OpenOptions, Permissions},
    io,
    os::{
        macos::fs::MetadataExt as _,
        unix::fs::{FileExt as _, MetadataExt as _, PermissionsExt as _},
    },
    path::{Path, PathBuf},
};

use kogu_tool::{Control, Problem, Progress, format};
use rustix::fs::{Access, CWD, CloneFlags, Gid};
use tempfile::{Builder, NamedTempFile};

use super::{Document, content::unreadable};
use crate::disk::{self, Stamp};

/// `CLONE_ACL` of `sys/clonefile.h`. The copy has the access control list of the file.
const CLONE_ACL: CloneFlags = CloneFlags::from_bits_retain(4);
/// `UF_IMMUTABLE`, `UF_APPEND`, `SF_IMMUTABLE`, and `SF_APPEND` of `sys/stat.h`. The
/// Finder calls such a file locked.
const LOCKED: u32 = 0x2 | 0x4 | 0x0002_0000 | 0x0004_0000;
/// The part of the mode that the app keeps.
const PERMISSIONS: u32 = 0o7777;
/// `_DELETE_OK` of `sys/unistd.h`. The name of the file can point to another file.
const DELETE_OK: Access = Access::from_bits_retain(1 << 12);
/// The number of bytes that the app copies at once.
const BLOCK: u64 = 1 << 20;

/// The result of a save.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Saved {
    /// The size of the file, in bytes.
    pub size: u64,
    /// The number of other names (hard links) of the replaced file. They keep the old
    /// content.
    pub other_names: u64,
}

/// The file that gives its permissions, its extended attributes, and its access control
/// list to the new file.
struct Template<'a> {
    file: &'a File,
    path: &'a Path,
    metadata: Metadata,
    /// Whether the content is equal to the open file of the document.
    is_base: bool,
}

impl Document {
    /// Writes the changes into the file. The permissions, the extended attributes, and
    /// the access control list stay. The function runs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns a problem if another program changed the file, if the file is locked, if
    /// the app cannot write into the folder, or if the user cancels the save. The file
    /// then has its old content.
    pub fn save(&mut self, control: &Control) -> Result<Saved, Problem> {
        let path = self.path().to_path_buf();
        self.check_state()?;
        let metadata = fs::symlink_metadata(&path).map_err(|error| cannot_write(&path, &error))?;
        check_permission(&path, &metadata)?;
        let other_names = metadata.nlink().saturating_sub(1);
        let template = Template {
            file: &self.file,
            path: &path,
            metadata,
            is_base: true,
        };
        let file = self.write(&path, Some(&template), control)?;
        // The write can need some seconds, so the state can differ now.
        self.check_state()?;
        let file = file
            .persist(&path)
            .map_err(|error| cannot_write(&path, &error.error))?;
        self.finish(path, file, other_names)
    }

    /// Writes the document into another file, and continues with it. The function
    /// replaces an existing file, so the app asks the user first. A new file gets the
    /// permissions and the extended attributes of the present file, unless they forbid a
    /// change.
    ///
    /// # Errors
    ///
    /// Returns a problem if the app cannot write the file, or if the user cancels the
    /// save.
    pub fn save_as(&mut self, path: &Path, control: &Control) -> Result<Saved, Problem> {
        let failed = |error| cannot_write(path, &error);
        if path.try_exists().map_err(failed)? {
            let (target, metadata) = disk::local_file(path)?;
            if target == self.path() && !self.is_outdated() {
                return self.save(control);
            }
            check_permission(&target, &metadata)?;
            let (file, metadata) = disk::open(&target).map_err(failed)?;
            let other_names = metadata.nlink().saturating_sub(1);
            let template = Template {
                file: &file,
                path: &target,
                metadata,
                is_base: false,
            };
            let new = self.write(&target, Some(&template), control)?;
            let new = new.persist(&target).map_err(|error| failed(error.error))?;
            return self.finish(target, new, other_names);
        }
        let name = path.file_name().ok_or_else(|| {
            Problem::new("The document has no name.").hint("Type a name for the file.")
        })?;
        let folder = fs::canonicalize(folder(path)).map_err(failed)?;
        let target = folder.join(name);
        let source = self.path().to_path_buf();
        let metadata = self.file.metadata().ok();
        // The new file could not change if it had the protection of the present file.
        let metadata = metadata.filter(|metadata| {
            !self.is_outdated() && check_permission(self.path(), metadata).is_ok()
        });
        let template = metadata.map(|metadata| Template {
            file: &self.file,
            path: &source,
            metadata,
            is_base: true,
        });
        let file = self.write(&target, template.as_ref(), control)?;
        let file = file
            .persist_noclobber(&target)
            .map_err(|error| failed(error.error))?;
        self.finish(target, file, 0)
    }

    fn check_state(&self) -> Result<(), Problem> {
        if self.is_outdated() {
            let name = format::file_name(self.path());
            return Err(Problem::new(format!("Another program changed {name}."))
                .hint("Save the document with another name, or open the file again."));
        }
        Ok(())
    }

    /// Writes the content into a temporary file in the folder of `target`.
    fn write(
        &self,
        target: &Path,
        template: Option<&Template<'_>>,
        control: &Control,
    ) -> Result<NamedTempFile, Problem> {
        control.check()?;
        let failed = |error| cannot_write(target, &error);
        let file = Builder::new()
            .prefix(".kogu-")
            .make_in(folder(target), |path| create(path, template))
            .map_err(failed)?;
        let base = template
            .filter(|template| template.is_base)
            .map(|_| &self.file);
        self.write_pieces(file.as_file(), base.is_some(), target, control)?;
        if let Some(template) = template {
            keep_owner(&file, &template.metadata, target)?;
            let mode = template.metadata.mode() & PERMISSIONS;
            let permissions = Permissions::from_mode(mode);
            fs::set_permissions(file.path(), permissions).map_err(failed)?;
        }
        file.as_file().sync_all().map_err(failed)?;
        control.check()?;
        Ok(file)
    }

    /// Writes all pieces. A copy of the open file already contains the pieces that did
    /// not move.
    fn write_pieces(
        &self,
        file: &File,
        is_copy: bool,
        target: &Path,
        control: &Control,
    ) -> Result<(), Problem> {
        let failed = |error| cannot_write(target, &error);
        let total = self.content.len();
        let mut buffer = Vec::new();
        let mut position = 0;
        for piece in self.content.pieces() {
            if is_copy && piece.position_in(&self.file) == Some(position) {
                position += piece.len();
                continue;
            }
            let mut offset = 0;
            while offset < piece.len() {
                control.check()?;
                let length = (piece.len() - offset).min(BLOCK);
                buffer.resize(usize::try_from(length).unwrap_or_default(), 0);
                piece
                    .read(offset, &mut buffer)
                    .map_err(|error| unreadable(self.path(), &error))?;
                file.write_all_at(&buffer, position).map_err(failed)?;
                offset += length;
                position += length;
                control.report(Progress {
                    done: position,
                    total: Some(total),
                    text: format!("{} of {}", format::bytes(position), format::bytes(total)),
                });
            }
        }
        file.set_len(total).map_err(failed)
    }

    fn finish(&mut self, path: PathBuf, file: File, other_names: u64) -> Result<Saved, Problem> {
        // Without the synchronization, a power failure can bring the old file back. The
        // new content is complete in both cases.
        if let Ok(folder) = File::open(folder(&path)) {
            let _ = folder.sync_all();
        }
        let metadata = file
            .metadata()
            .map_err(|error| Problem::unreadable(&path, &error))?;
        let size = metadata.len();
        self.continue_with(path.into(), file, Stamp::new(&metadata));
        Ok(Saved { size, other_names })
    }
}

/// Returns the folder of a file.
fn folder(path: &Path) -> &Path {
    match path.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    }
}

/// Checks that the user can change the file. A rename would ignore the permissions of
/// the old file.
fn check_permission(path: &Path, metadata: &Metadata) -> Result<(), Problem> {
    let name = format::file_name(path);
    if metadata.st_flags() & LOCKED != 0 {
        return Err(Problem::new(format!("{name} is locked."))
            .hint("Unlock the file in the Finder, or save the document with another name."));
    }
    // An access control list can also deny the replacement. The temporary file has the same
    // list, so the app could not rename or remove it.
    let is_denied = |access| rustix::fs::access(path, access).is_err();
    if is_denied(Access::WRITE_OK) || is_denied(DELETE_OK) {
        return Err(
            Problem::new(format!("The permissions of {name} do not allow a change."))
                .hint("Save the document with another name."),
        );
    }
    Ok(())
}

/// Creates a file at a new path. The file is a copy of the template with all of its
/// information.
fn create(path: &Path, template: Option<&Template<'_>>) -> io::Result<File> {
    let Some(template) = template else {
        let mut options = OpenOptions::new();
        return options.read(true).write(true).create_new(true).open(path);
    };
    match rustix::fs::fclonefileat(template.file, CWD, path, CLONE_ACL) {
        Ok(()) => {}
        Err(rustix::io::Errno::EXIST) => return Err(io::ErrorKind::AlreadyExists.into()),
        // Only APFS has clones, and both files must be on one volume.
        Err(_) => copy(template.path, path)?,
    }
    let mut options = OpenOptions::new();
    options.read(true).write(true).open(path).inspect_err(|_| {
        let _ = fs::remove_file(path);
    })
}

/// Copies a file with all of its information. On macOS, `fs::copy` copies the access
/// control list only if the new file already exists.
pub(super) fn copy(from: &Path, to: &Path) -> io::Result<()> {
    File::create_new(to)?;
    fs::copy(from, to).inspect_err(|_| {
        let _ = fs::remove_file(to);
    })?;
    Ok(())
}

/// Gives the new file the owner and the group of the old file.
fn keep_owner(file: &NamedTempFile, old: &Metadata, target: &Path) -> Result<(), Problem> {
    let metadata = || {
        let metadata = file.as_file().metadata();
        metadata.map_err(|error| cannot_write(target, &error))
    };
    if metadata()?.gid() != old.gid() {
        // The check below finds a failure.
        let _ = rustix::fs::fchown(file.as_file(), None, Some(Gid::from_raw(old.gid())));
    }
    let new = metadata()?;
    if (new.uid(), new.gid()) != (old.uid(), old.gid()) {
        let name = format::file_name(target);
        return Err(
            Problem::new(format!("{name} belongs to another user or another group."))
                .hint("Save the document with another name."),
        );
    }
    Ok(())
}

fn cannot_write(path: &Path, error: &io::Error) -> Problem {
    let name = format::file_name(path);
    match error.kind() {
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => Problem::new(
            format!("macOS does not let Kogu write into the folder of {name}."),
        )
        .hint("Save the document in another folder."),
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => {
            Problem::new(format!("The disk has not enough space for {name}."))
                .hint("Make space on the disk, or save the document on another disk.")
        }
        io::ErrorKind::NotFound => Problem::new(format!("The folder of {name} does not exist."))
            .hint("Save the document in another folder."),
        io::ErrorKind::AlreadyExists => Problem::new(format!("{name} already exists."))
            .hint("Save the document again to replace the file."),
        _ => Problem::new(format!("Kogu cannot write {name}. {error}.")),
    }
}
