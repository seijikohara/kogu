//! The extended attributes and the access control lists of files.

use std::{
    ffi::{CStr, CString},
    fs::File,
    io,
    os::{fd::AsRawFd as _, unix::ffi::OsStrExt as _},
    path::Path,
    ptr,
};

/// `_DELETE_OK` of `sys/unistd.h`. The crate `libc` does not have the constant.
const DELETE_OK: libc::c_int = 1 << 12;

/// Copies the extended attributes of a file, such as the tags of the Finder.
///
/// # Errors
///
/// Returns an error if the volume of the new file has no extended attributes, or if an
/// attribute is too large for the volume.
pub fn copy_attributes(from: &File, to: &File) -> io::Result<()> {
    copy(from, to, libc::COPYFILE_XATTR)
}

/// Copies the access control list of a file. The entries that a file inherits come from the
/// folder of the new file.
///
/// # Errors
///
/// Returns an error if the volume of the new file has no access control lists, or if the
/// user cannot change the permissions of the new file.
pub fn copy_access_list(from: &File, to: &File) -> io::Result<()> {
    copy(from, to, libc::COPYFILE_ACL)
}

/// Copies the information about a file: the permissions, the flags, the times, the extended
/// attributes, and the access control list. The content of the new file stays.
///
/// macOS ignores a failure for the flags and for the owner, because some volumes have none.
///
/// # Errors
///
/// Returns an error in the cases of [`copy_attributes`] and [`copy_access_list`].
pub fn copy_metadata(from: &File, to: &File) -> io::Result<()> {
    copy(from, to, libc::COPYFILE_METADATA)
}

fn copy(from: &File, to: &File, parts: libc::copyfile_flags_t) -> io::Result<()> {
    let (from, to) = (from.as_raw_fd(), to.as_raw_fd());
    // SAFETY: Both descriptors are open until the end of the call. The function accepts a
    // null pointer in place of a state.
    check(unsafe { libc::fcopyfile(from, to, ptr::null_mut(), parts) })
}

/// Removes an extended attribute from a file.
///
/// # Errors
///
/// Returns an error if the file does not have the attribute.
pub fn remove_attribute(file: &File, name: &CStr) -> io::Result<()> {
    // SAFETY: The descriptor is open and the name lives until the end of the call.
    check(unsafe { libc::fremovexattr(file.as_raw_fd(), name.as_ptr(), 0) })
}

/// Checks that the user can remove or replace the file at a path. An access control list
/// can deny the removal.
///
/// # Errors
///
/// Returns an error if the user cannot remove the file, or if the file does not exist.
pub fn check_removal(path: &Path) -> io::Result<()> {
    let path = CString::new(path.as_os_str().as_bytes())?;
    // SAFETY: The text ends with a zero byte, and it lives until the end of the call.
    check(unsafe { libc::access(path.as_ptr(), DELETE_OK) })
}

fn check(result: libc::c_int) -> io::Result<()> {
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, process::Command};

    use super::*;

    fn run(program: &str, arguments: &[&str], path: &Path) -> String {
        let output = Command::new(program).args(arguments).arg(path).output();
        let output = output.unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    #[test]
    fn a_copy_contains_only_the_requested_part() {
        let folder = tempfile::tempdir().unwrap();
        let new = |name: &str| {
            let path = folder.path().join(name);
            fs::write(&path, name).unwrap();
            path
        };
        let (from, to) = (new("from"), new("to"));
        run("/usr/bin/xattr", &["-w", "com.example.a", "1"], &from);
        run("/bin/chmod", &["+a", "everyone deny delete"], &from);
        let (old, file) = (File::open(&from).unwrap(), File::open(&to).unwrap());
        let has_attribute = || run("/usr/bin/xattr", &[], &to).contains("com.example.a");
        let has_list = || run("/bin/ls", &["-le"], &to).contains("deny delete");

        copy_attributes(&old, &file).unwrap();
        assert_eq!((has_attribute(), has_list()), (true, false));
        remove_attribute(&file, c"com.example.a").unwrap();
        assert!(remove_attribute(&file, c"com.example.a").is_err());
        check_removal(&to).unwrap();

        copy_access_list(&old, &file).unwrap();
        assert_eq!((has_attribute(), has_list()), (false, true));
        let error = check_removal(&to).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(fs::read(&to).unwrap(), b"to");
        for path in [&from, &to] {
            run("/bin/chmod", &["-N"], path);
        }
        assert!(check_removal(&folder.path().join("missing")).is_err());
    }

    #[test]
    fn a_copy_of_the_information_keeps_the_content() {
        let folder = tempfile::tempdir().unwrap();
        let (from, to) = (folder.path().join("from"), folder.path().join("to"));
        fs::write(&from, "from").unwrap();
        fs::write(&to, "to").unwrap();
        run("/bin/chmod", &["751"], &from);
        run("/bin/chmod", &["+a", "everyone allow execute"], &from);
        run("/usr/bin/chflags", &["hidden"], &from);
        run("/usr/bin/xattr", &["-w", "com.example.a", "1"], &from);
        copy_metadata(&File::open(&from).unwrap(), &File::open(&to).unwrap()).unwrap();
        let list = run("/bin/ls", &["-leO"], &to);
        for part in ["-rwxr-x--x", "hidden", "everyone allow execute"] {
            assert!(list.contains(part), "{part}: {list}");
        }
        assert!(run("/usr/bin/xattr", &[], &to).contains("com.example.a"));
        assert_eq!(fs::read(&to).unwrap(), b"to");
    }
}
