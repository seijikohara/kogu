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
    sync::Arc,
};

use kogu_tool::{Control, Problem, Progress, format};
use rustix::{
    fs::{Access, CWD, CloneFlags, Gid},
    io::Errno,
};
use tempfile::{Builder, NamedTempFile, PersistError};

use super::{
    Document,
    base::{Base, LOCKED},
    content::unreadable,
    document::State,
};
use crate::disk::{self, Stamp};

/// `CLONE_ACL` of `sys/clonefile.h`. The copy has the access control list of the file.
const CLONE_ACL: CloneFlags = CloneFlags::from_bits_retain(4);
/// The part of the mode that the app keeps.
const PERMISSIONS: u32 = 0o7777;
/// `_DELETE_OK` of `sys/unistd.h`. The name of the file can point to another file.
const DELETE_OK: Access = Access::from_bits_retain(1 << 12);
/// The next step after the loss of the old content.
const LOST_HINT: &str = "Open the file again, and repeat your changes.";
/// The number of bytes that the app copies at once.
const BLOCK: u64 = 1 << 20;
/// The largest number of written bytes that macOS can keep in the memory. The user cannot
/// stop the last synchronization, so it must have little work on a slow disk.
const UNSTORED_LIMIT: u64 = 8 << 20;

/// The functions of a volume. The tests replace them, because they have only one volume.
#[derive(Clone, Copy)]
pub(super) struct Volume {
    /// Creates a clone of a file at a new path.
    pub clone: fn(&File, &Path) -> io::Result<()>,
    /// Moves the written bytes from the memory of the Mac to the disk.
    pub write_back: fn(&File) -> io::Result<()>,
}

/// The functions of macOS.
const VOLUME: Volume = Volume {
    clone: clone_file,
    write_back: kogu_macos::write_back,
};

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
pub(super) struct Template<'a> {
    pub file: &'a File,
    pub metadata: Metadata,
    /// Whether the content is equal to the unchanged bytes of the document.
    pub is_base: bool,
}

/// A complete file with a temporary name.
pub(super) struct Written {
    pub file: NamedTempFile,
    /// The unchanged bytes of the new document. No other program knows the temporary file,
    /// so they are equal to the content.
    base: Base,
    stamp: Stamp,
}

impl Document {
    /// Writes the changes into the file. The permissions, the extended attributes, and
    /// the access control list stay. The function runs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns a problem if another program changed the file, or if the app cannot check a
    /// change. The function also fails if the file is locked, if the app cannot write into
    /// the folder, or if the user cancels the save. The file then has its old content.
    pub fn save(&mut self, control: &Control) -> Result<Saved, Problem> {
        let path = self.path().to_path_buf();
        self.check_state()?;
        let metadata = fs::symlink_metadata(&path).map_err(|error| cannot_write(&path, &error))?;
        check_permission(&path, &metadata)?;
        let other_names = metadata.nlink().saturating_sub(1);
        let template = Template {
            file: &self.file,
            metadata,
            is_base: true,
        };
        let new = self.write(&path, Some(&template), control)?;
        // The write can need some seconds, so the state can differ now.
        self.check_state()?;
        let file = new.file.persist(&path);
        let file = file.map_err(|error| cannot_write(&path, &error.error))?;
        self.finish(path, file, new.base, new.stamp)
            .map(|size| Saved { size, other_names })
    }

    /// Writes the document into another file, and continues with it. The function
    /// replaces an existing file, so the app asks the user first. A new file gets the
    /// permissions and the extended attributes of the present file, unless they forbid a
    /// change.
    ///
    /// # Errors
    ///
    /// Returns a problem if the app cannot write the file, if the user cancels the save, or
    /// if the old content is lost. The last one can happen only on another volume than the
    /// one of the temporary files.
    pub fn save_as(&mut self, path: &Path, control: &Control) -> Result<Saved, Problem> {
        let failed = |error| cannot_write(path, &error);
        if path.try_exists().map_err(failed)? {
            let (target, metadata) = disk::local_file(path)?;
            // The save fails if the app cannot check the content of the present file.
            if target == self.path() && self.state() != State::Changed {
                return self.save(control);
            }
            self.check_old_content()?;
            check_permission(&target, &metadata)?;
            let (file, metadata) = disk::open(&target).map_err(failed)?;
            let other_names = metadata.nlink().saturating_sub(1);
            let template = Template {
                file: &file,
                metadata,
                is_base: false,
            };
            let new = self.write(&target, Some(&template), control)?;
            self.check_old_content()?;
            let file = new.file.persist(&target);
            let file = file.map_err(|error| failed(error.error))?;
            return self
                .finish(target, file, new.base, new.stamp)
                .map(|size| Saved { size, other_names });
        }
        let name = path.file_name().ok_or_else(|| {
            Problem::new("The document has no name.").hint("Type a name for the file.")
        })?;
        let folder = fs::canonicalize(folder(path)).map_err(failed)?;
        let target = folder.join(name);
        self.check_old_content()?;
        let metadata = self.file.metadata().ok();
        // The new file could not change if it had the protection of the present file.
        let metadata = metadata.filter(|metadata| {
            self.state() != State::Changed && check_permission(self.path(), metadata).is_ok()
        });
        let template = metadata.map(|metadata| Template {
            file: &self.file,
            metadata,
            is_base: true,
        });
        let mut new = self.write(&target, template.as_ref(), control)?;
        if template.is_some() && self.state() == State::Changed {
            // The template can contain bytes of the other program.
            new = self.write(&target, None, control)?;
        }
        self.check_old_content()?;
        let file = give_free_name(new.file, &target, rename_to_free_name);
        let file = file.map_err(failed)?;
        self.finish(target, file, new.base, new.stamp)
            .map(|size| Saved {
                size,
                other_names: 0,
            })
    }

    fn check_state(&self) -> Result<(), Problem> {
        let name = format::file_name(self.path());
        match self.state() {
            State::Same => Ok(()),
            State::Unknown => Err(Problem::new(format!(
                "Kogu cannot check whether another program changed {name}."
            ))
            .hint("Save the document with another name.")),
            State::Changed => {
                let hint = if self.has_old_content() {
                    "Save the document with another name, or open the file again."
                } else {
                    LOST_HINT
                };
                Err(Problem::new(format!("Another program changed {name}.")).hint(hint))
            }
        }
    }

    fn check_old_content(&self) -> Result<(), Problem> {
        if self.has_old_content() {
            return Ok(());
        }
        let name = format::file_name(self.path());
        Err(Problem::new(format!(
            "Another program changed {name} while it was open, so Kogu no longer has the old \
             content."
        ))
        .hint(LOST_HINT))
    }

    /// Writes the content into a temporary file in the folder of `target`.
    fn write(
        &self,
        target: &Path,
        template: Option<&Template<'_>>,
        control: &Control,
    ) -> Result<Written, Problem> {
        self.write_with(VOLUME, target, template, control)
    }

    /// Writes the content like [`Self::write`], with other functions of the volume.
    pub(super) fn write_with(
        &self,
        volume: Volume,
        target: &Path,
        template: Option<&Template<'_>>,
        control: &Control,
    ) -> Result<Written, Problem> {
        control.check()?;
        let failed = |error| cannot_write(target, &error);
        let mut has_content = false;
        let file = Builder::new()
            .prefix(".kogu-")
            .make_in(folder(target), |path| {
                let file;
                (file, has_content) = create(path, template, volume)?;
                Ok(file)
            })
            .map_err(failed)?;
        let is_clone = has_content && template.is_some_and(|template| template.is_base);
        self.write_pieces(file.as_file(), is_clone, volume, target, control)?;
        if let Some(template) = template {
            keep_owner(&file, &template.metadata, target)?;
            let mode = template.metadata.mode() & PERMISSIONS;
            let permissions = Permissions::from_mode(mode);
            fs::set_permissions(file.path(), permissions).map_err(failed)?;
        }
        kogu_macos::flush(file.as_file()).map_err(failed)?;
        control.check()?;
        let handle = file.as_file().try_clone().map_err(failed)?;
        let base = self.new_base(&Arc::new(handle)).map_err(failed)?;
        let stamp = Stamp::new(&file.as_file().metadata().map_err(failed)?);
        Ok(Written { file, base, stamp })
    }

    /// Writes all pieces. A clone of the open file already contains the pieces that did
    /// not move.
    fn write_pieces(
        &self,
        file: &File,
        is_clone: bool,
        volume: Volume,
        target: &Path,
        control: &Control,
    ) -> Result<(), Problem> {
        let failed = |error| cannot_write(target, &error);
        let total = self.content.len();
        let mut buffer = Vec::new();
        let mut position = 0;
        let mut unstored = 0;
        for piece in self.content.pieces() {
            if is_clone && piece.position_in(&self.base.file) == Some(position) {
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
                unstored += length;
                if unstored >= UNSTORED_LIMIT {
                    (volume.write_back)(file).map_err(failed)?;
                    unstored = 0;
                }
                control.report(Progress {
                    done: position,
                    total: Some(total),
                    text: format!("{} of {}", format::bytes(position), format::bytes(total)),
                });
            }
        }
        file.set_len(total).map_err(failed)
    }

    /// Continues with the new file, and returns its size. The parameter `written` is the
    /// state before the file got its name.
    fn finish(
        &mut self,
        path: PathBuf,
        file: File,
        base: Base,
        written: Stamp,
    ) -> Result<u64, Problem> {
        // Without the synchronization, a power failure can bring the old file back. The
        // new content is complete in both cases.
        if let Ok(folder) = File::open(folder(&path)) {
            let _ = folder.sync_all();
        }
        let metadata = file
            .metadata()
            .map_err(|error| Problem::unreadable(&path, &error))?;
        let present = Stamp::new(&metadata);
        // The new name changes only the information about the file. Another program can
        // already have a new content for the file, and the document must notice it.
        let stamp = if present.has_same_time(&written) {
            present
        } else {
            written
        };
        self.continue_with(path.into(), Arc::new(file), base, stamp);
        Ok(written.size())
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

/// Renames a file, and fails if another file has the name.
pub(super) fn rename_to_free_name(
    file: NamedTempFile,
    target: &Path,
) -> Result<File, PersistError> {
    file.persist_noclobber(target)
}

/// Gives a complete file its name. A file that already has the name stays.
///
/// Some volumes cannot refuse the name of another file during a rename, for example a disk
/// with exFAT. On such a volume, the function first reserves the name with an empty file.
pub(super) fn give_free_name(
    file: NamedTempFile,
    target: &Path,
    rename: fn(NamedTempFile, &Path) -> Result<File, PersistError>,
) -> io::Result<File> {
    let failure = match rename(file, target) {
        Ok(file) => return Ok(file),
        Err(failure) => failure,
    };
    if failure.error.raw_os_error() != Some(Errno::NOTSUP.raw_os_error()) {
        return Err(failure.error);
    }
    File::create_new(target)?;
    failure.file.persist(target).map_err(|failure| {
        let _ = fs::remove_file(target);
        failure.error
    })
}

/// Creates a file at a new path with the information of the template. Returns also
/// whether the file has the content of the template.
fn create(
    path: &Path,
    template: Option<&Template<'_>>,
    volume: Volume,
) -> io::Result<(File, bool)> {
    let open = |is_new| {
        let mut options = OpenOptions::new();
        options.read(true).write(true).create_new(is_new).open(path)
    };
    let remove = |_: &io::Error| {
        let _ = fs::remove_file(path);
    };
    let Some(template) = template else {
        return Ok((open(true)?, false));
    };
    match (volume.clone)(template.file, path) {
        Ok(()) => Ok((open(false).inspect_err(remove)?, true)),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Err(error),
        // A copy of the content here could not stop, and it would report no progress. The
        // caller writes the content in blocks.
        Err(_) => {
            let file = open(true)?;
            kogu_macos::copy_metadata(template.file, &file).inspect_err(remove)?;
            Ok((file, false))
        }
    }
}

/// Creates a clone with all information of the file. Only APFS has clones, and both files
/// must be on one volume.
fn clone_file(file: &File, path: &Path) -> io::Result<()> {
    Ok(rustix::fs::fclonefileat(file, CWD, path, CLONE_ACL)?)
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
