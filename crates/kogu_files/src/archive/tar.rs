//! The list of a tar archive.

use std::{
    cell::Cell,
    io::{self, Read, Seek, SeekFrom},
    rc::Rc,
};

use kogu_tool::{Control, Problem, Progress, format};
use tar::{Archive, Entries, Entry as TarEntry, EntryType};

use super::listing::{End, Entry, Kind, Listing, is_executable};

/// The size of a tar header, in bytes.
pub const HEADER: usize = 512;
/// The highest number of bytes between two entries. The part contains long names, and the
/// crate reads all of them into the memory.
const NAMES_LIMIT: u64 = 4_000_000;
/// The highest number of decompressed bytes. The tool needs some minutes for them.
const CONTENT_LIMIT: u64 = 100_000_000_000;
/// The number of bytes that the tool skips at once.
const BLOCK: usize = 256 * 1024;

/// Returns whether the bytes are the header of an entry. The header contains the sum of
/// its bytes.
pub fn is_header(head: &[u8]) -> bool {
    let Some(header) = head.get(..HEADER) else {
        return false;
    };
    let header = tar::Header::from_byte_slice(header);
    let bytes = header.as_bytes();
    // The field with the sum counts as eight spaces.
    let sum: u32 = bytes[..148]
        .iter()
        .chain(&bytes[156..])
        .map(|byte| u32::from(*byte))
        .sum();
    header
        .cksum()
        .is_ok_and(|expected| expected == sum + 8 * 32)
}

/// Lists the entries of a compressed archive. The function decompresses all of it.
///
/// # Errors
///
/// Returns a problem if the user cancels the tool.
pub fn list_stream(
    reader: impl Read,
    format: &'static str,
    control: &Control,
) -> Result<Listing, Problem> {
    let budget = Rc::new(Cell::new(0));
    let mut archive = Archive::new(Limited {
        reader,
        budget: Rc::clone(&budget),
    });
    let entries = archive.entries();
    let mut buffer = vec![0; BLOCK];
    let mut content = 0;
    let mut skip = |entry: &mut dyn Read| -> Result<Option<End>, Problem> {
        loop {
            control.check()?;
            match entry.read(&mut buffer) {
                Ok(0) => return Ok(None),
                Ok(read) => content += read as u64,
                Err(_) => return Ok(Some(End::Damage)),
            }
            if content > CONTENT_LIMIT {
                return Ok(Some(End::Size));
            }
        }
    };
    list(entries, format, &budget, control, &mut skip)
}

/// Lists the entries of an archive without a compression. The function skips the content
/// of the files.
///
/// # Errors
///
/// Returns a problem if the user cancels the tool.
pub fn list_file(reader: impl Read + Seek, control: &Control) -> Result<Listing, Problem> {
    let budget = Rc::new(Cell::new(0));
    let mut archive = Archive::new(Limited {
        reader,
        budget: Rc::clone(&budget),
    });
    let entries = archive.entries_with_seek();
    list(entries, "tar", &budget, control, &mut |_| Ok(None))
}

/// Skips the content of an entry, and returns the reason for an early end.
type Skip<'a> = dyn FnMut(&mut dyn Read) -> Result<Option<End>, Problem> + 'a;

fn list<R: Read>(
    entries: io::Result<Entries<'_, R>>,
    format: &'static str,
    budget: &Cell<u64>,
    control: &Control,
    skip: &mut Skip<'_>,
) -> Result<Listing, Problem> {
    let mut listing = Listing::new(format);
    let Ok(mut entries) = entries else {
        listing.end = Some(End::Damage);
        return Ok(listing);
    };
    loop {
        control.check()?;
        budget.set(NAMES_LIMIT);
        let mut entry = match entries.next() {
            None => break,
            Some(Ok(entry)) => entry,
            Some(Err(_)) => {
                listing.end = Some(End::Damage);
                break;
            }
        };
        budget.set(u64::MAX);
        if let Some(item) = describe(&entry)
            && !listing.add(item)
        {
            break;
        }
        if let Some(end) = skip(&mut entry)? {
            listing.end = Some(end);
            break;
        }
        control.report(Progress {
            done: listing.entries.len() as u64,
            total: None,
            text: format::count(listing.entries.len(), "item"),
        });
    }
    Ok(listing)
}

/// Returns the description of an entry, or `None` for general settings.
fn describe<R: Read>(entry: &TarEntry<'_, R>) -> Option<Entry> {
    let path = String::from_utf8_lossy(&entry.path_bytes()).into_owned();
    let target = || {
        let target = entry.link_name_bytes().unwrap_or_default();
        String::from_utf8_lossy(&target).into_owned()
    };
    let kind = match entry.header().entry_type() {
        EntryType::Directory => Kind::Folder,
        EntryType::Symlink => Kind::Link(Some(target())),
        EntryType::Link => Kind::HardLink(target()),
        EntryType::Char | EntryType::Block | EntryType::Fifo => Kind::Special,
        EntryType::XGlobalHeader => return None,
        _ => Kind::File,
    };
    let mode = entry.header().mode().ok();
    Some(Entry {
        is_executable: kind == Kind::File && is_executable(&path, mode),
        size: if kind == Kind::File { entry.size() } else { 0 },
        path,
        kind,
        packed: None,
        is_encrypted: false,
    })
}

/// A reader that fails after a number of bytes. The owner changes the number.
struct Limited<R> {
    reader: R,
    budget: Rc<Cell<u64>>,
}

impl<R: Read> Read for Limited<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let read = self.reader.read(buffer)?;
        let budget = self.budget.get().checked_sub(read as u64);
        let budget = budget.ok_or_else(|| io::Error::other("The names are too long"))?;
        self.budget.set(budget);
        Ok(read)
    }
}

impl<R: Seek> Seek for Limited<R> {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.reader.seek(position)
    }
}
