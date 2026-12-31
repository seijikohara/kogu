//! Writing files without the loss of an earlier content.

use std::{
    ffi::CStr,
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
/// The attribute with the text encoding of the earlier content. TextEdit reads the name.
const TEXT_ENCODING: &CStr = c"com.apple.TextEncoding";
/// The largest number of symbolic links that point to each other. macOS has the same limit.
const LINK_LIMIT: usize = 32;

/// Writes a file, or replaces its content. A failure leaves the earlier content.
///
/// The present file keeps its permissions, its extended attributes, and its access control
/// list. A secret gets no access control list, because the list can let other users read.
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
    let present = Present::new(&path)?;
    let mode = match &present {
        _ if is_secret => SECRET_FILE_MODE,
        Some(present) => present.mode,
        None => FILE_MODE,
    };
    let folder = path.parent().unwrap_or_else(|| Path::new("/"));
    let mut file = Builder::new()
        .prefix(".kogu-")
        .permissions(Permissions::from_mode(SECRET_FILE_MODE))
        .tempfile_in(folder)?;
    write(file.as_file_mut())?;
    if let Some(present) = &present {
        present.give_attributes(file.as_file(), is_secret);
    }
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

/// The information about the file that gets a new content.
struct Present {
    mode: u32,
    /// The file, or `None` if the user can only write into it.
    file: Option<File>,
}

impl Present {
    /// Reads the information. The user must be able to write into the file and to remove
    /// the file. A new name ignores the protection of the content. The list of the earlier
    /// file could prevent the removal of the temporary file.
    fn new(path: &Path) -> io::Result<Option<Self>> {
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
        kogu_macos::check_removal(path)?;
        Ok(Some(Self {
            mode: metadata.permissions().mode() & PERMISSIONS,
            file: File::open(path).ok(),
        }))
    }

    /// Copies the extended attributes and the access control list to the new file. The
    /// content is more important, so the function ignores a volume that cannot have them.
    ///
    /// The new file also gets `com.apple.quarantine`, the mark of a download. The new
    /// content can come from the same download, and macOS must still check it. macOS writes
    /// the current time into the copy of the mark, as for a copy with `cp -p`.
    fn give_attributes(&self, new: &File, is_secret: bool) {
        let Some(file) = &self.file else {
            return;
        };
        let _ = kogu_macos::copy_attributes(file, new);
        // The new content can have another encoding.
        let _ = kogu_macos::remove_attribute(new, TEXT_ENCODING);
        if !is_secret {
            let _ = kogu_macos::copy_access_list(file, new);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{os::unix::fs::symlink, process::Command};

    use super::*;

    fn run(program: &str, arguments: &[&str], path: &Path) -> String {
        let output = Command::new(program).args(arguments).arg(path).output();
        let output = output.unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    fn set_attribute(path: &Path, name: &str, value: &str) {
        run("/usr/bin/xattr", &["-w", name, value], path);
    }

    /// Returns the extended attributes. macOS itself adds `com.apple.provenance`.
    fn attributes(path: &Path) -> Vec<String> {
        let list = run("/usr/bin/xattr", &[], path);
        let names = list.lines().filter(|name| *name != "com.apple.provenance");
        let mut attributes: Vec<_> = names
            .map(|name| {
                let value = run("/usr/bin/xattr", &["-p", name], path);
                format!("{name}={}", value.trim_end())
            })
            .collect();
        attributes.sort();
        attributes
    }

    /// Returns the entries of the access control list.
    fn access(path: &Path) -> Vec<String> {
        let list = run("/bin/ls", &["-le"], path);
        list.lines()
            .skip(1)
            .map(|line| line.trim().to_owned())
            .collect()
    }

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

    #[test]
    fn a_file_keeps_its_attributes_and_its_access_list() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.txt");
        fs::write(&path, "first").unwrap();
        set_mode(&path, 0o640);
        set_attribute(&path, "com.apple.metadata:_kMDItemUserTags", "Red");
        for entry in ["everyone allow read", "group:staff deny writesecurity"] {
            run("/bin/chmod", &["+a", entry], &path);
        }
        let expected = (attributes(&path), access(&path));
        assert_eq!((expected.0.len(), expected.1.len()), (1, 2), "{expected:?}");
        write(&path, b"second", false).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second");
        assert_eq!((attributes(&path), access(&path)), expected);
        assert_eq!(mode(&path), 0o640);
        assert_eq!(names(folder.path()), ["a.txt"]);
    }

    #[test]
    fn a_download_keeps_its_mark() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.sh");
        fs::write(&path, "first").unwrap();
        let mark = "0081;5f0c8e5a;Safari;";
        set_attribute(&path, "com.apple.quarantine", mark);
        write(&path, b"second", false).unwrap();
        let attributes = attributes(&path);
        assert_eq!(attributes.len(), 1, "{attributes:?}");
        assert!(attributes[0].starts_with("com.apple.quarantine="));
    }

    #[test]
    fn a_file_loses_the_name_of_its_earlier_encoding() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.txt");
        fs::write(&path, "first").unwrap();
        set_attribute(&path, "com.apple.TextEncoding", "SHIFT_JIS;2561");
        set_attribute(&path, "com.example.note", "value");
        write(&path, "第二".as_bytes(), false).unwrap();
        assert_eq!(attributes(&path), ["com.example.note=value"]);
    }

    #[test]
    fn a_saved_secret_gets_no_access_list() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("key.txt");
        fs::write(&path, "public").unwrap();
        set_attribute(&path, "com.example.note", "value");
        run("/bin/chmod", &["+a", "everyone allow read"], &path);
        write(&path, b"secret", true).unwrap();
        assert_eq!(attributes(&path), ["com.example.note=value"]);
        assert_eq!(access(&path), [""; 0]);
        assert_eq!(mode(&path), 0o600);
    }

    #[test]
    fn a_file_with_a_protection_against_its_removal_stays() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.txt");
        fs::write(&path, "first").unwrap();
        run("/bin/chmod", &["+a", "everyone deny delete"], &path);
        let error = write(&path, b"second", false).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(fs::read(&path).unwrap(), b"first");
        assert_eq!(names(folder.path()), ["a.txt"]);
        run("/bin/chmod", &["-N"], &path);
    }

    /// The new file has the attributes only if the app can read the earlier one.
    #[test]
    fn a_file_without_readable_attributes_gets_the_new_content() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.txt");
        fs::write(&path, "first").unwrap();
        set_mode(&path, 0o200);
        write(&path, b"second", false).unwrap();
        assert_eq!(mode(&path), 0o200);
        set_mode(&path, 0o600);
        assert_eq!(fs::read(&path).unwrap(), b"second");
    }
}
