//! The list of a 7z archive.

use std::{fs::File, io::BufReader, path::Path};

use kogu_tool::{Control, Problem, format};
use sevenz_rust2::{Archive, Error, Password};

use super::listing::{Entry, Kind, Listing, damaged, is_executable};

/// The memory for the list of the entries, in KiB.
const MEMORY_LIMIT: usize = 512 * 1024;
/// The mark of 7-Zip for a mode of Unix in the upper half of the attributes.
const HAS_MODE: u32 = 0x8000;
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
    let mut reader = BufReader::new(file);
    let password = Password::empty();
    let archive = Archive::read_with_memory_limit(&mut reader, &password, MEMORY_LIMIT);
    let archive = archive.map_err(|error| match error {
        Error::PasswordRequired | Error::MaybeBadPassword(_) => {
            let name = format::file_name(path);
            Problem::new(format!("The names in {name} are encrypted."))
                .hint("Open the archive with the app that created it.")
        }
        _ => damaged(path),
    })?;
    let mut listing = Listing::new("7z");
    for (index, entry) in archive.files.iter().enumerate() {
        control.check()?;
        let attributes = entry.windows_attributes;
        let mode = (attributes & HAS_MODE != 0).then_some(attributes >> 16);
        let kind = if entry.is_directory {
            Kind::Folder
        } else if mode.is_some_and(|mode| mode & TYPE == SYMBOLIC_LINK) {
            // The archive compresses the target together with other files.
            Kind::Link(None)
        } else {
            Kind::File
        };
        let is_file = kind == Kind::File;
        let is_accepted = listing.add(Entry {
            is_executable: is_file && is_executable(&entry.name, mode),
            path: entry.name.clone(),
            kind,
            size: if is_file { entry.size } else { 0 },
            packed: None,
            is_encrypted: archive.is_file_encrypted(index),
        });
        if !is_accepted {
            break;
        }
    }
    Ok(listing)
}
