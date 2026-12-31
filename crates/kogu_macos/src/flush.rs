//! Waiting until a disk contains the content of a file.

use std::{fs::File, io, os::fd::AsRawFd as _};

use crate::check;

/// Waits until the disk contains the content of a file, also after a power failure.
///
/// # Errors
///
/// Returns an error if the volume cannot store the content.
pub fn flush(file: &File) -> io::Result<()> {
    flush_with(|| file.sync_all(), || write_back(file))
}

/// Waits until the disk receives the written bytes. The disk can still keep the bytes in its
/// own memory, so the function is faster than [`flush`].
///
/// # Errors
///
/// Returns an error if the volume cannot store the content.
pub fn write_back(file: &File) -> io::Result<()> {
    loop {
        // SAFETY: The descriptor is open until the end of the call.
        match check(unsafe { libc::fsync(file.as_raw_fd()) }) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            result => return result,
        }
    }
}

/// Calls `complete`, which also empties the memory of the disk. Some network volumes do not
/// support the function, for example with many SMB servers. Then the function calls `simple`.
fn flush_with(
    complete: impl FnOnce() -> io::Result<()>,
    simple: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    match complete() {
        Err(error) if is_unsupported(&error) => simple(),
        result => result,
    }
}

fn is_unsupported(error: &io::Error) -> bool {
    // The file system of WebDAV returns `ENOTTY`.
    matches!(
        error.raw_os_error(),
        Some(libc::ENOTSUP | libc::EOPNOTSUPP | libc::ENOTTY)
    )
}

#[cfg(test)]
mod tests {
    use std::io::{Read as _, Seek as _, Write as _};

    use super::*;

    #[test]
    fn a_volume_without_the_complete_function_uses_the_simple_function() {
        for code in [libc::ENOTSUP, libc::EOPNOTSUPP, libc::ENOTTY] {
            let complete = || Err(io::Error::from_raw_os_error(code));
            flush_with(complete, || Ok(())).unwrap();
            let failure = || Err(io::Error::from_raw_os_error(libc::EIO));
            let error = flush_with(complete, failure).unwrap_err();
            assert_eq!(error.raw_os_error(), Some(libc::EIO), "{code}");
        }
    }

    #[test]
    fn another_failure_of_the_complete_function_stays() {
        let simple = || -> io::Result<()> { panic!("the simple function") };
        flush_with(|| Ok(()), simple).unwrap();
        for code in [libc::EIO, libc::ENOSPC, libc::EDQUOT, libc::EINVAL] {
            let complete = || Err(io::Error::from_raw_os_error(code));
            let error = flush_with(complete, simple).unwrap_err();
            assert_eq!(error.raw_os_error(), Some(code));
        }
    }

    #[test]
    fn a_file_keeps_its_content() {
        let mut file = tempfile::tempfile().unwrap();
        file.write_all(b"first").unwrap();
        write_back(&file).unwrap();
        file.write_all(b" second").unwrap();
        flush(&file).unwrap();
        file.rewind().unwrap();
        let mut content = String::new();
        file.read_to_string(&mut content).unwrap();
        assert_eq!(content, "first second");
    }
}
