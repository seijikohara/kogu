//! Checks files directly before they move to the Trash.
//!
//! The check does not trust the earlier result. It visits the folders again, and it
//! compares all bytes of each file with a file that stays.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

use kogu_tool::{Control, Problem, Progress, format, is_cloud_only};

use super::search::{self, BUFFER, Candidate, Places};
use crate::{
    disk::{self, Identity, Stamp},
    walk::Skipped,
};

/// The next step after each problem of the check.
const HINT: &str = "Kogu moved no file. Search again.";

/// Checks that an equal file stays for each file in `paths`. A file that stays is in one
/// of the folders, and it is not another name of a file in `paths`. The result has the path
/// of the equal file for each file.
///
/// # Errors
///
/// Returns a problem with the name of the first file that must stay.
pub fn check(
    roots: &[PathBuf],
    includes_hidden: bool,
    paths: &[PathBuf],
    control: &Control,
) -> Result<HashMap<PathBuf, PathBuf>, Problem> {
    let selected = selected(paths)?;
    let identities: HashSet<Identity> = selected.values().map(|file| file.identity).collect();
    let sizes: HashSet<u64> = selected.values().map(|file| file.size).collect();
    let mut found = HashSet::new();
    let mut staying: HashMap<u64, Vec<Candidate>> = HashMap::new();
    let mut skipped = Skipped::default();
    // The user can also select a file in a protected place.
    search::visit(
        roots,
        includes_hidden,
        &Places::default(),
        &mut skipped,
        control,
        &mut |file| {
            if selected.contains_key(&file.path) {
                found.insert(file.path);
            } else if sizes.contains(&file.size) && !identities.contains(&file.identity) {
                staying.entry(file.size).or_default().push(file);
            }
        },
    )?;
    if let Some(path) = selected.keys().find(|path| !found.contains(*path)) {
        return Err(Problem::new(format!(
            "{} is not a file that the search can find.",
            path.display()
        ))
        .hint(HINT));
    }
    let total = selected.values().map(|file| file.size).sum();
    let mut done = 0;
    let mut used = BTreeMap::new();
    let mut result = HashMap::new();
    for (path, file) in &selected {
        control.report(Progress {
            done,
            total: Some(total),
            text: format!("Compares {}", format::file_name(path)),
        });
        let copies = staying.get(&file.size).map_or(&[][..], Vec::as_slice);
        let (copy, stamp) = equal_file(path, copies, control)?.ok_or_else(|| {
            Problem::new(format!("No copy of {} stays.", path.display()))
                .hint("Kogu moved no file. Search again, and keep one file of each group.")
        })?;
        used.insert(path.clone(), file.stamp);
        result.insert(path.clone(), copy.clone());
        used.insert(copy, stamp);
        done += file.size;
    }
    // Another program can change a file while the check reads the next one.
    for (path, stamp) in used {
        let metadata = fs::symlink_metadata(&path);
        if !metadata.is_ok_and(|metadata| Stamp::new(&metadata) == stamp) {
            let message = format!("{} changed during the check.", path.display());
            return Err(Problem::new(message).hint(HINT));
        }
    }
    Ok(result)
}

struct Selected {
    size: u64,
    identity: Identity,
    stamp: Stamp,
}

fn selected(paths: &[PathBuf]) -> Result<BTreeMap<PathBuf, Selected>, Problem> {
    let mut selected = BTreeMap::new();
    for path in paths {
        let metadata = fs::symlink_metadata(path)
            .map_err(|error| Problem::unreadable(path, &error).hint(HINT))?;
        if !metadata.is_file() || is_cloud_only(&metadata) {
            let message = format!("{} is not a file on the disk.", path.display());
            return Err(Problem::new(message).hint(HINT));
        }
        let file = Selected {
            size: metadata.len(),
            identity: Identity::new(&metadata),
            stamp: Stamp::new(&metadata),
        };
        selected.insert(path.clone(), file);
    }
    Ok(selected)
}

/// Returns the first copy with the same bytes as the file, and its state.
fn equal_file(
    path: &Path,
    copies: &[Candidate],
    control: &Control,
) -> Result<Option<(PathBuf, Stamp)>, Problem> {
    for copy in copies {
        match compare(path, &copy.path, control) {
            Ok(Some(stamp)) => return Ok(Some((copy.path.clone(), stamp))),
            // An unreadable copy proves nothing, so another one must be equal.
            Ok(None) | Err(_) => control.check()?,
        }
    }
    control.check()?;
    Ok(None)
}

/// Compares all bytes of two files. The function returns the state of the second file if
/// both are equal.
fn compare(first: &Path, second: &Path, control: &Control) -> io::Result<Option<Stamp>> {
    let (mut first, metadata) = disk::open(first)?;
    let (mut second, copy) = disk::open(second)?;
    if metadata.len() != copy.len() || Identity::new(&metadata) == Identity::new(&copy) {
        return Ok(None);
    }
    let mut left = vec![0; BUFFER];
    let mut right = vec![0; BUFFER];
    let mut length = 0;
    loop {
        if control.is_canceled() {
            return Err(io::Error::other("The user canceled the tool"));
        }
        let read = fill(&mut first, &mut left)?;
        if read != fill(&mut second, &mut right)? || left[..read] != right[..read] {
            return Ok(None);
        }
        length += read as u64;
        if read < BUFFER {
            break;
        }
    }
    Ok((length == metadata.len()).then(|| Stamp::new(&copy)))
}

/// Reads until the buffer is full or the file ends.
fn fill(file: &mut impl Read, buffer: &mut [u8]) -> io::Result<usize> {
    let mut length = 0;
    while length < buffer.len() {
        match file.read(&mut buffer[length..]) {
            Ok(0) => break,
            Ok(read) => length += read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(length)
}
