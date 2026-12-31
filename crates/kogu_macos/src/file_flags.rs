//! The flags of files, such as the lock of the Finder.

use std::{
    ffi::CString,
    fs::File,
    io,
    os::{fd::AsRawFd as _, unix::ffi::OsStrExt as _},
    path::Path,
};

/// Replaces the flags of an open file. The header `sys/stat.h` lists the flags.
///
/// # Errors
///
/// Returns an error if the user cannot change the flags.
pub fn set_file_flags(file: &File, flags: u32) -> io::Result<()> {
    // SAFETY: The descriptor is open until the end of the call.
    check(unsafe { libc::fchflags(file.as_raw_fd(), flags) })
}

/// Replaces the flags of the file at a path. The function follows no symbolic link at the
/// end of the path.
///
/// # Errors
///
/// Returns an error if the user cannot change the flags.
pub fn set_file_flags_at(path: &Path, flags: u32) -> io::Result<()> {
    let path = CString::new(path.as_os_str().as_bytes())?;
    // SAFETY: The text ends with a zero byte, and it lives until the end of the call.
    check(unsafe { libc::lchflags(path.as_ptr(), flags) })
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
    use std::{fs, os::macos::fs::MetadataExt as _};

    use super::*;

    #[test]
    fn a_locked_file_can_lose_its_lock() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("ファイル");
        fs::write(&path, "x").unwrap();
        let file = File::open(&path).unwrap();
        let flags = || fs::metadata(&path).unwrap().st_flags();
        // `UF_IMMUTABLE` and `UF_HIDDEN` of `sys/stat.h`.
        set_file_flags(&file, 0x8002).unwrap();
        assert_eq!(flags(), 0x8002);
        assert!(fs::remove_file(&path).is_err());
        set_file_flags(&file, 0x8000).unwrap();
        assert_eq!(flags(), 0x8000);
        set_file_flags_at(&path, 0x2).unwrap();
        assert_eq!(flags(), 0x2);
        set_file_flags_at(&path, 0).unwrap();
        fs::remove_file(&path).unwrap();
        assert!(set_file_flags_at(&path, 0).is_err());
    }
}
