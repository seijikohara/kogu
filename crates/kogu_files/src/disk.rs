//! Information about files that several tools share.

use std::{
    ffi::OsStr,
    fs::{self, File, Metadata, OpenOptions},
    io,
    os::{
        macos::fs::MetadataExt as _,
        unix::fs::{MetadataExt as _, OpenOptionsExt as _},
    },
    path::{Path, PathBuf},
    time::SystemTime,
};

use jiff::{Timestamp, tz::TimeZone};
use kogu_tool::Problem;
use rustix::fs::OFlags;

/// `SF_DATALESS` of `sys/stat.h`. The content of the file is only on a server, and a
/// program that reads the file starts a download.
const DATALESS: u32 = 0x4000_0000;
/// `UF_HIDDEN` of `sys/stat.h`. The Finder does not show the file.
const HIDDEN: u32 = 0x8000;
/// The unit of `st_blocks`, in bytes.
const BLOCK: u64 = 512;

/// Returns whether the content of a file or of a folder is only in iCloud.
pub fn is_cloud_only(metadata: &Metadata) -> bool {
    has_cloud_flag(metadata.st_flags())
}

fn has_cloud_flag(flags: u32) -> bool {
    flags & DATALESS != 0
}

/// Returns whether the Finder hides an entry of a folder.
pub fn is_hidden(name: &OsStr, metadata: &Metadata) -> bool {
    name.as_encoded_bytes().starts_with(b".") || metadata.st_flags() & HIDDEN != 0
}

/// Returns the space that a file uses on the disk, in bytes.
pub fn used(metadata: &Metadata) -> u64 {
    metadata.blocks().saturating_mul(BLOCK)
}

/// Returns the number of the volume of a file.
pub fn device(metadata: &Metadata) -> u64 {
    metadata.dev()
}

/// Identifies the content of a file. All hard links of a file have the same value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Identity {
    device: u64,
    inode: u64,
}

impl Identity {
    /// Returns the identity of a file.
    pub fn new(metadata: &Metadata) -> Self {
        Self {
            device: metadata.dev(),
            inode: metadata.ino(),
        }
    }
}

/// The state of a file. A change of the content also changes the state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    identity: Identity,
    size: u64,
    /// The time of the last change of the content, in seconds and in nanoseconds. A program
    /// can set it.
    modified: (i64, i64),
    /// The time of the last change of the content or of the information, such as the
    /// permissions, the name, and the tags. No program can set it.
    changed: (i64, i64),
}

impl Stamp {
    /// Returns the state of a file.
    pub fn new(metadata: &Metadata) -> Self {
        Self {
            identity: Identity::new(metadata),
            size: metadata.len(),
            modified: (metadata.mtime(), metadata.mtime_nsec()),
            changed: (metadata.ctime(), metadata.ctime_nsec()),
        }
    }

    /// Returns whether both states belong to one file. The file can have several names.
    pub fn is_same_file(&self, other: &Self) -> bool {
        self.identity == other.identity
    }

    /// Returns whether the content is probably the same. Only the information about the
    /// file can differ. A program that restores the time of a changed file deceives the
    /// function, so nothing that replaces or removes the file relies on it alone.
    pub fn has_same_time(&self, other: &Self) -> bool {
        let Self { changed, .. } = *other;
        Self { changed, ..*self } == *other
    }

    /// Returns the size of the file, in bytes.
    pub fn size(&self) -> u64 {
        self.size
    }
}

/// Opens a file for reading. The function follows no symbolic link, and it does not wait
/// for a named pipe.
///
/// # Errors
///
/// Returns an error if the path is not a readable file, or if the file is only in iCloud.
pub fn open(path: &Path) -> io::Result<(File, Metadata)> {
    // The access to the content would start a download.
    if is_cloud_only(&fs::symlink_metadata(path)?) {
        return Err(io::Error::other("The file is only in iCloud"));
    }
    let flags = OFlags::NOFOLLOW | OFlags::NONBLOCK;
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(flags.bits().cast_signed())
        .open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(io::Error::other("The entry is not a file"));
    }
    Ok((file, metadata))
}

/// Returns the path without symbolic links, and the information about its file.
///
/// # Errors
///
/// Returns a problem if the path is not a readable file, or if the file is only in
/// iCloud.
pub fn local_file(path: &Path) -> Result<(PathBuf, Metadata), Problem> {
    let (target, metadata) = file(path)?;
    if is_cloud_only(&metadata) {
        return Err(only_in_cloud(
            path,
            "Download the file in the Finder first.",
        ));
    }
    Ok((target, metadata))
}

fn only_in_cloud(path: &Path, hint: &str) -> Problem {
    let name = kogu_tool::format::file_name(path);
    Problem::new(format!("{name} is only in iCloud.")).hint(hint)
}

/// Returns a problem for a folder whose list of entries is only in iCloud.
pub fn folder_only_in_cloud(path: &Path) -> Problem {
    only_in_cloud(path, "Open the folder in the Finder first.")
}

/// Returns the path without symbolic links, and the information about its file. The
/// content can be only in iCloud.
///
/// # Errors
///
/// Returns a problem if the path is not a file.
pub fn file(path: &Path) -> Result<(PathBuf, Metadata), Problem> {
    let unreadable = |error| Problem::unreadable(path, &error);
    let target = fs::canonicalize(path).map_err(unreadable)?;
    let metadata = fs::symlink_metadata(&target).map_err(unreadable)?;
    if metadata.is_dir() {
        return Err(unreadable(io::ErrorKind::IsADirectory.into()));
    }
    if !metadata.is_file() {
        let name = kogu_tool::format::file_name(path);
        return Err(
            Problem::new(format!("{name} is not a file with a content.")).hint("Choose a file."),
        );
    }
    Ok((target, metadata))
}

/// Returns the path of a folder without symbolic links.
///
/// # Errors
///
/// Returns a problem if the path is not a folder, or if its list of entries is only in
/// iCloud.
pub fn folder(path: &Path) -> Result<PathBuf, Problem> {
    let unreadable = |error| Problem::unreadable(path, &error);
    let target = fs::canonicalize(path).map_err(unreadable)?;
    let metadata = fs::symlink_metadata(&target).map_err(unreadable)?;
    if !metadata.is_dir() {
        let name = kogu_tool::format::file_name(path);
        return Err(Problem::new(format!("{name} is not a folder.")).hint("Choose a folder."));
    }
    if is_cloud_only(&metadata) {
        return Err(folder_only_in_cloud(path));
    }
    Ok(target)
}

/// Returns a date and a time, such as `31 December 2026, 14:05:09`.
pub fn date(time: SystemTime, zone: &TimeZone) -> String {
    Timestamp::try_from(time).map_or_else(
        |_| "Unknown".to_owned(),
        |time| {
            time.to_zoned_datetime(zone.clone())
                .strftime("%-d %B %Y, %H:%M:%S")
                .to_string()
        },
    )
}

#[cfg(test)]
mod tests {
    use std::{os::unix::fs::symlink, time::Duration};

    use super::*;

    #[test]
    fn the_flag_of_a_file_in_icloud_is_dataless() {
        // `SF_DATALESS` in the header `sys/stat.h` of the macOS SDK.
        assert!(has_cloud_flag(0x4000_0020));
        assert!(!has_cloud_flag(0x0000_8020));
    }

    #[test]
    fn a_link_and_a_folder_do_not_open_as_a_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.txt");
        fs::write(&path, "four").unwrap();
        let link = folder.path().join("link");
        symlink(&path, &link).unwrap();
        assert_eq!(open(&path).unwrap().1.len(), 4);
        assert!(open(&link).is_err());
        assert!(open(folder.path()).is_err());
        assert_eq!(file(&link).unwrap().0, fs::canonicalize(&path).unwrap());
        assert!(file(folder.path()).unwrap_err().message.contains("folder"));
        assert!(
            super::folder(&path)
                .unwrap_err()
                .message
                .contains("a.txt is not")
        );
        assert!(file(&folder.path().join("missing")).is_err());
    }

    #[test]
    fn a_change_of_the_content_changes_the_stamp() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.txt");
        fs::write(&path, "four").unwrap();
        let stamp = Stamp::new(&fs::metadata(&path).unwrap());
        assert_eq!(stamp, Stamp::new(&fs::metadata(&path).unwrap()));
        fs::write(&path, "five!").unwrap();
        assert_ne!(stamp, Stamp::new(&fs::metadata(&path).unwrap()));
        // A program can write the same number of bytes, and then set the old time.
        let old = fs::metadata(&path).unwrap();
        let file = OpenOptions::new().write(true).open(&path).unwrap();
        fs::write(&path, "nine!").unwrap();
        file.set_modified(old.modified().unwrap()).unwrap();
        let new = fs::metadata(&path).unwrap();
        assert_eq!(old.modified().unwrap(), new.modified().unwrap());
        assert_ne!(Stamp::new(&old), Stamp::new(&new));
        assert!(Stamp::new(&old).has_same_time(&Stamp::new(&new)));
    }

    #[test]
    fn a_date_is_in_the_time_zone() {
        // `TZ=Asia/Tokyo date -r 1798693509` gives the time.
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(1_798_693_509);
        let zone = TimeZone::fixed(jiff::tz::offset(9));
        assert_eq!(date(time, &zone), "31 December 2026, 14:05:09");
    }
}
