//! Writing files without the loss of an earlier content.

use std::{
    fs::{self, File, OpenOptions, Permissions},
    io::{self, Write as _},
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
};

use tempfile::Builder;

/// The permissions of a file with a secret. Only the user can read the file.
const SECRET_FILE_MODE: u32 = 0o600;
/// The permissions of other new files.
const FILE_MODE: u32 = 0o644;
/// The part of the mode that contains the permissions.
const PERMISSIONS: u32 = 0o7777;
/// The largest number of symbolic links that point to each other. macOS has the same limit.
const LINK_LIMIT: usize = 32;

/// Writes a file, or replaces its content. A failure leaves the earlier content.
///
/// # Errors
///
/// Returns an error if the app cannot write into the folder, or if the user cannot write
/// into the present file.
pub fn write(path: &Path, content: &[u8], is_secret: bool) -> io::Result<()> {
    replace(path, is_secret, |file| file.write_all(content))
}

/// Writes a temporary file in the same folder, and then renames it. The end of the
/// function removes the temporary file after a failure.
fn replace(
    path: &Path,
    is_secret: bool,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    let path = target_of(path)?;
    let present = mode_of(&path)?;
    let mode = if is_secret {
        SECRET_FILE_MODE
    } else {
        present.unwrap_or(FILE_MODE)
    };
    let folder = path.parent().unwrap_or_else(|| Path::new("/"));
    let mut file = Builder::new()
        .prefix(".kogu-")
        .permissions(Permissions::from_mode(SECRET_FILE_MODE))
        .tempfile_in(folder)?;
    write(file.as_file_mut())?;
    file.as_file()
        .set_permissions(Permissions::from_mode(mode))?;
    // The new content must be on the disk before the name leaves the earlier one.
    file.as_file().sync_all()?;
    file.persist(&path).map_err(|failure| failure.error)?;
    Ok(())
}

/// Follows symbolic links, because a new name would replace the link itself. The last
/// target does not need to exist.
fn target_of(path: &Path) -> io::Result<PathBuf> {
    let mut path = path.to_path_buf();
    for _ in 0..LINK_LIMIT {
        let Ok(target) = fs::read_link(&path) else {
            return Ok(path);
        };
        path = path.parent().unwrap_or(Path::new("/")).join(target);
    }
    Err(io::Error::other("The symbolic links have no end"))
}

/// Returns the permissions of a present file. The user must be able to write into it,
/// because a new name ignores its protection.
fn mode_of(path: &Path) -> io::Result<Option<u32>> {
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    if !metadata.is_file() {
        let message = "The name belongs to a folder or a device";
        return Err(io::Error::new(io::ErrorKind::InvalidInput, message));
    }
    OpenOptions::new().write(true).open(path)?;
    Ok(Some(metadata.permissions().mode() & PERMISSIONS))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    fn set_mode(path: &Path, mode: u32) {
        fs::set_permissions(path, Permissions::from_mode(mode)).unwrap();
    }

    fn names(folder: &Path) -> Vec<String> {
        let entries = fs::read_dir(folder).unwrap();
        let mut names: Vec<_> = entries
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_failure_leaves_the_earlier_content_and_no_other_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.txt");
        fs::write(&path, "earlier").unwrap();
        let full = |file: &mut File| {
            file.write_all(b"half")?;
            Err(io::Error::from(io::ErrorKind::StorageFull))
        };
        let error = replace(&path, false, full).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::StorageFull);
        assert_eq!(fs::read(&path).unwrap(), b"earlier");
        assert!(replace(&folder.path().join("b.txt"), false, full).is_err());
        assert_eq!(names(folder.path()), ["a.txt"]);
        assert!(write(&folder.path().join("none/a.txt"), b"", true).is_err());
        assert!(write(folder.path(), b"", false).is_err());
    }

    #[test]
    fn a_file_keeps_its_permissions() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.sh");
        write(&path, b"first and long", false).unwrap();
        assert_eq!(mode(&path), 0o644);
        set_mode(&path, 0o755);
        write(&path, b"second", false).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second");
        assert_eq!(mode(&path), 0o755);
        set_mode(&path, 0o444);
        let error = write(&path, b"third", false).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(fs::read(&path).unwrap(), b"second");
    }

    #[test]
    fn only_the_user_can_read_a_saved_secret() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("key.txt");
        fs::write(&path, "public").unwrap();
        let mut early = None;
        replace(&path, true, |file| {
            early = Some(file.metadata()?.permissions().mode() & 0o777);
            file.write_all(b"secret")
        })
        .unwrap();
        assert_eq!(early, Some(0o600), "the content is a secret from the start");
        assert_eq!(mode(&path), 0o600);
        assert_eq!(fs::read(&path).unwrap(), b"secret");
    }

    #[test]
    fn a_symbolic_link_stays() {
        let folder = tempfile::tempdir().unwrap();
        fs::create_dir(folder.path().join("data")).unwrap();
        let file = folder.path().join("data/file");
        let link = folder.path().join("link");
        symlink("data/file", &link).unwrap();
        // The first save creates the missing target.
        for content in [&b"first"[..], b"second"] {
            write(&link, content, false).unwrap();
            assert_eq!(fs::read(&file).unwrap(), content);
            assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        }
        assert_eq!(names(&folder.path().join("data")), ["file"]);
        let ring = folder.path().join("ring");
        symlink("ring", &ring).unwrap();
        assert!(write(&ring, b"", false).is_err());
    }
}
