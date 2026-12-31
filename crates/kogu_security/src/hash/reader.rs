//! Calculates the hashes of a text or of a file of any size.

use std::{fs, io::Read as _, path::Path, thread};

use kogu_tool::{Content, Control, Problem, Progress, format};

use super::method::Hasher;

/// The part of a file that the tool reads at once, in bytes. Each hash uses one thread
/// per part, so a small part would create too many threads.
const PART: usize = 4 * 1024 * 1024;
/// The data below which one thread calculates all hashes, in bytes.
const THREAD_LIMIT: usize = 64 * 1024;
/// The size of a file that shows its progress, in bytes.
const PROGRESS_LIMIT: u64 = 100_000_000;

/// Gives all data to all calculations.
///
/// # Errors
///
/// Returns a problem if the file is not readable, or if the user canceled the tool.
pub fn feed(
    content: Content<'_>,
    hashers: &mut [Box<dyn Hasher>],
    control: &Control,
) -> Result<u64, Problem> {
    match content {
        Content::Text(text) => {
            for part in text.as_bytes().chunks(PART) {
                control.check()?;
                update(hashers, part);
            }
            Ok(text.len() as u64)
        }
        Content::File(path) => feed_file(path, hashers, control),
    }
}

fn feed_file(
    path: &Path,
    hashers: &mut [Box<dyn Hasher>],
    control: &Control,
) -> Result<u64, Problem> {
    let unreadable = |error| Problem::unreadable(path, &error);
    let metadata = fs::metadata(path).map_err(unreadable)?;
    // A device or a pipe can have no end.
    if !metadata.is_file() && !metadata.is_dir() {
        let name = format::file_name(path);
        return Err(Problem::new(format!("{name} is not a file.")).hint("Choose a file."));
    }
    let mut file = fs::File::open(path).map_err(unreadable)?;
    let total = metadata.len();
    let mut part = Vec::new();
    let mut done = 0;
    loop {
        control.check()?;
        part.clear();
        let read = file.by_ref().take(PART as u64).read_to_end(&mut part);
        if read.map_err(unreadable)? == 0 {
            return Ok(done);
        }
        update(hashers, &part);
        done += part.len() as u64;
        if total > PROGRESS_LIMIT {
            control.report(Progress {
                done,
                total: Some(total),
                text: format!("{} of {}", format::bytes(done), format::bytes(total)),
            });
        }
    }
}

fn update(hashers: &mut [Box<dyn Hasher>], part: &[u8]) {
    if part.len() < THREAD_LIMIT || hashers.len() < 2 {
        for hasher in hashers {
            hasher.update(part);
        }
        return;
    }
    thread::scope(|scope| {
        for hasher in hashers {
            scope.spawn(|| hasher.update(part));
        }
    });
}
