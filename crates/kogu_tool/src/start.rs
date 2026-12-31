//! The first bytes of a file for [`crate::Tool::recognize`].

use std::{
    fs::{self, File, Metadata},
    io::Read as _,
    os::macos::fs::MetadataExt as _,
    path::Path,
};

/// `SF_DATALESS` of `sys/stat.h`. The content of the file is only on a server, and a
/// program that reads the file starts a download.
const DATALESS: u32 = 0x4000_0000;

/// What the start page can know about the content of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Start {
    /// The first bytes of the file.
    Content(Vec<u8>),
    /// The content is not on this Mac. A tool can recognize the file only by its name.
    CloudOnly,
}

impl Start {
    /// Reads the first bytes of a file, `length` bytes at most. The function reads nothing
    /// from a file whose content is not on this Mac, because macOS would download the
    /// complete file.
    ///
    /// The result is `None` for a folder, for a device, and for a file that is not
    /// readable. A pipe is not a file, because the function would wait for its other end.
    pub fn read(path: &Path, length: u64) -> Option<Self> {
        Self::read_with(path, length, is_cloud_only)
    }

    /// Reads the first bytes of a file. The parameter `is_cloud_only` lets a test replace
    /// the flag that only macOS can set.
    fn read_with(path: &Path, length: u64, is_cloud_only: fn(&Metadata) -> bool) -> Option<Self> {
        let metadata = fs::metadata(path).ok()?;
        if !metadata.is_file() {
            return None;
        }
        if is_cloud_only(&metadata) {
            return Some(Self::CloudOnly);
        }
        let mut content = Vec::new();
        let file = File::open(path).ok()?;
        file.take(length).read_to_end(&mut content).ok()?;
        Some(Self::Content(content))
    }

    /// Returns the first bytes, or `None` if the content is not on this Mac.
    pub fn content(self) -> Option<Vec<u8>> {
        match self {
            Self::Content(content) => Some(content),
            Self::CloudOnly => None,
        }
    }
}

/// Returns whether the content of a file or of a folder is not on this Mac. iCloud or another
/// service has the content.
pub fn is_cloud_only(metadata: &Metadata) -> bool {
    has_cloud_flag(metadata.st_flags())
}

fn has_cloud_flag(flags: u32) -> bool {
    flags & DATALESS != 0
}

#[cfg(test)]
mod tests {
    use std::{os::unix::fs::PermissionsExt as _, process::Command};

    use super::*;

    #[test]
    fn the_flag_of_a_file_without_its_content_is_dataless() {
        // `SF_DATALESS` in the header `sys/stat.h` of the macOS SDK.
        assert!(has_cloud_flag(0x4000_0020));
        assert!(!has_cloud_flag(0x0000_8020));
    }

    #[test]
    fn a_start_has_a_limit() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.txt");
        fs::write(&path, "content").unwrap();
        let start = |length| Start::read(&path, length)?.content();
        assert_eq!(start(4).unwrap(), b"cont");
        assert_eq!(start(100).unwrap(), b"content");
        assert_eq!(Start::read(folder.path(), 4), None);
        assert_eq!(Start::read(&folder.path().join("missing"), 4), None);
    }

    #[test]
    fn a_pipe_does_not_stop_the_start_page() {
        let folder = tempfile::tempdir().unwrap();
        let pipe = folder.path().join("pipe.pem");
        let status = Command::new("/usr/bin/mkfifo").arg(&pipe).status();
        assert!(status.unwrap().success());
        assert_eq!(Start::read(&pipe, 4), None);
    }

    #[test]
    fn a_file_without_its_content_stays_closed() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.txt");
        fs::write(&path, "content").unwrap();
        // The function would return `None` after an attempt to open the file.
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
        assert_eq!(Start::read_with(&path, 4, |_| false), None);
        let start = Start::read_with(&path, 4, |_| true);
        assert_eq!(start, Some(Start::CloudOnly));
        assert_eq!(start.unwrap().content(), None);
    }
}
