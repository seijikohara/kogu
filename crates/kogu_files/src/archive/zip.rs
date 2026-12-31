//! The list of a ZIP archive.

use std::{
    fs::File,
    io::{BufReader, Read as _},
    path::Path,
};

use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use kogu_tool::{Control, Problem};
use zip::ZipArchive;

use super::listing::{Entry, Kind, Listing, damaged, is_executable};

/// The longest target of a symbolic link, in bytes. macOS has a limit of 1,024 bytes.
const TARGET_LIMIT: u64 = 4096;
/// The part of the mode with the type of the file.
const TYPE: u32 = 0o170_000;
const SYMBOLIC_LINK: u32 = 0o120_000;

/// Lists the entries of an archive.
///
/// # Errors
///
/// Returns a problem if the archive has no readable list, or if the user cancels the
/// tool.
pub fn list(path: &Path, file: File, control: &Control) -> Result<Listing, Problem> {
    let mut archive = ZipArchive::new(BufReader::new(file)).map_err(|_| damaged(path))?;
    control.check()?;
    let mut listing = Listing::new("ZIP");
    listing.has_equal_paths = archive.has_duplicate_names();
    let mut detector = EncodingDetector::new(Iso2022JpDetection::Deny);
    for name in archive.file_names_raw() {
        if std::str::from_utf8(name).is_err() {
            detector.feed(name, false);
            detector.feed(b"\n", false);
            listing.encoding = Some("");
        }
    }
    // Windows and old programs write names in the encoding of the system without a mark.
    let encoding = detector.guess(None, Utf8Detection::Deny);
    listing.encoding = listing.encoding.map(|_| encoding.name());
    for index in 0..archive.len() {
        control.check()?;
        let mut entry = {
            let entry = archive.by_index_data(index).map_err(|_| damaged(path))?;
            let raw = entry.name_raw();
            let name = match std::str::from_utf8(raw) {
                Ok(name) => name.to_owned(),
                Err(_) => encoding.decode_without_bom_handling(raw).0.into_owned(),
            };
            let mode = entry.unix_mode();
            let kind = if mode.is_some_and(|mode| mode & TYPE == SYMBOLIC_LINK) {
                Kind::Link(None)
            } else if entry.is_dir() {
                Kind::Folder
            } else {
                Kind::File
            };
            Entry {
                is_executable: kind == Kind::File && is_executable(&name, mode),
                path: name,
                kind,
                size: entry.size(),
                packed: Some(entry.compressed_size()),
                is_encrypted: entry.encrypted(),
            }
        };
        if let Kind::Link(target) = &mut entry.kind {
            entry.size = 0;
            *target = read_target(&mut archive, index);
        }
        if !listing.add(entry) {
            break;
        }
    }
    Ok(listing)
}

/// Returns the target of a symbolic link. The content of the entry is the target.
fn read_target(archive: &mut ZipArchive<BufReader<File>>, index: usize) -> Option<String> {
    let entry = archive.by_index(index).ok()?;
    let mut target = String::new();
    entry.take(TARGET_LIMIT).read_to_string(&mut target).ok()?;
    Some(target)
}
