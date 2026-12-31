//! The tool that shows the content of an archive.

mod listing;
mod seven_zip;
mod tar;
#[cfg(test)]
mod tests;
mod tree;
mod zip;

use std::{
    fs::{self, File},
    io::{BufReader, Read, Seek as _},
    path::Path,
};

use bzip2::read::MultiBzDecoder;
use flate2::read::MultiGzDecoder;
use kogu_tool::{
    Clip, Confidence, Control, Fact, Field, Group, Info, Input, Problem, Recognition, Report, Tone,
    Tool, Trigger, Wants, format,
};
use lzma_rust2::XzReader;
use ruzstd::decoding::StreamingDecoder;

use crate::disk;
use listing::{End, Entry, Kind, Listing, leads_out, points_out, shorten};

static INFO: Info = Info {
    id: "archive",
    name: "Archive",
    summary: "Look into archives without unpacking them",
    group: Group::Files,
    keywords: &["zip", "tar", "7z", "tgz", "gzip", "compressed", "zip slip"],
    icon: "file-archive",
    contacts: None,
};

/// The extensions of archives.
const EXTENSIONS: &[&str] = &[
    ".zip", ".7z", ".tar", ".jar", ".war", ".apk", ".ipa", ".whl", ".xpi", ".vsix", ".nupkg",
];
/// The extensions of compressed archives. The tool decompresses all of the content.
const COMPRESSED_EXTENSIONS: &[&str] = &[
    ".tar.gz", ".tgz", ".tar.bz2", ".tbz2", ".tbz", ".tar.xz", ".txz", ".tar.zst", ".tzst",
];
/// The size of a compressed archive that needs a click, in bytes. The tool decompresses
/// about 100 MB per second.
const LIVE_LIMIT: u64 = 50_000_000;
/// The memory for the decompression of xz, in KiB. The highest level of `xz` needs 65 MB.
const XZ_MEMORY: u32 = 256 * 1024;
/// A content that is so many times larger than its compressed form is unusual.
const EXTREME_RATIO: u64 = 100;
/// The size of a content that can fill a disk with many similar files, in bytes.
const EXTREME_SIZE: u64 = 10_000_000;

/// Shows the content of an archive.
#[derive(Debug)]
pub struct Archive;

impl Tool for Archive {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn fields(&self, _: &Input) -> Vec<Field> {
        vec![
            Field::paths("source", "Archive", Wants::File)
                .help("Kogu reads ZIP, 7z, and tar archives, and it unpacks no file."),
        ]
    }

    fn trigger(&self, input: &Input) -> Trigger {
        let is_large = input.paths("source").first().is_some_and(|path| {
            has_extension(path, COMPRESSED_EXTENSIONS)
                && fs::metadata(path).is_ok_and(|metadata| metadata.len() > LIVE_LIMIT)
        });
        if is_large {
            Trigger::Request { label: "List" }
        } else {
            Trigger::Live
        }
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        control.check()?;
        let path = input.paths("source").first();
        let path = path.ok_or_else(|| Problem::new("There is no archive."))?;
        let (target, metadata) = disk::local_file(path)?;
        let (file, _) = disk::open(&target).map_err(|error| Problem::unreadable(path, &error))?;
        let listing = list(path, file, control)?;
        if listing.end == Some(End::Damage) && listing.entries.is_empty() {
            return Err(listing::damaged(path));
        }
        Ok(report(&listing, metadata.len()))
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Paths([path]) = clip else {
            return None;
        };
        if !has_extension(path, EXTENSIONS) && !has_extension(path, COMPRESSED_EXTENSIONS) {
            return None;
        }
        let metadata = fs::metadata(path).ok().filter(fs::Metadata::is_file)?;
        let description = format!("Archive with {}", format::bytes(metadata.len()));
        let input = Input::new("").with("source", vec![path.clone()]);
        Some(Recognition::new(Confidence::Likely, description, input))
    }
}

fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    let name = format::file_name(path).to_lowercase();
    extensions.iter().any(|extension| name.ends_with(extension))
}

/// Lists the entries. The first bytes decide about the format, and not the extension.
fn list(path: &Path, mut file: File, control: &Control) -> Result<Listing, Problem> {
    let unreadable = |error| Problem::unreadable(path, &error);
    let mut head = Vec::new();
    let mut start = (&file).take(tar::HEADER as u64);
    start.read_to_end(&mut head).map_err(unreadable)?;
    file.rewind().map_err(unreadable)?;
    if head.starts_with(b"PK") {
        return zip::list(path, file, control);
    }
    if head.starts_with(b"7z\xbc\xaf\x27\x1c") {
        return seven_zip::list(path, file, control);
    }
    if tar::is_header(&head) {
        return tar::list_file(BufReader::new(file), control);
    }
    let file = BufReader::new(file);
    if head.starts_with(b"\x1f\x8b") {
        list_stream(path, MultiGzDecoder::new(file), "tar with gzip", control)
    } else if head.starts_with(b"BZh") {
        list_stream(path, MultiBzDecoder::new(file), "tar with bzip2", control)
    } else if head.starts_with(b"\xfd7zXZ\0") {
        let reader = XzReader::new_mem_limit(file, true, XZ_MEMORY);
        list_stream(path, reader, "tar with xz", control)
    } else if head.starts_with(b"\x28\xb5\x2f\xfd") {
        let reader = StreamingDecoder::new(file).map_err(|_| listing::damaged(path))?;
        list_stream(path, reader, "tar with Zstandard", control)
    } else {
        let name = format::file_name(path);
        Err(
            Problem::new(format!("{name} is not an archive that Kogu can read."))
                .hint("Choose a ZIP, 7z, or tar archive."),
        )
    }
}

fn list_stream(
    path: &Path,
    mut reader: impl Read,
    format: &'static str,
    control: &Control,
) -> Result<Listing, Problem> {
    let mut head = Vec::new();
    let mut start = reader.by_ref().take(tar::HEADER as u64);
    let is_readable = start.read_to_end(&mut head).is_ok();
    if !tar::is_header(&head) {
        return Err(if is_readable {
            let name = format::file_name(path);
            Problem::new(format!(
                "{name} contains one compressed file and no archive."
            ))
            .hint("Decompress the file in the Finder.")
        } else {
            listing::damaged(path)
        });
    }
    tar::list_stream(head.chain(reader), format, control)
}

fn report(listing: &Listing, length: u64) -> Report {
    let entries = &listing.entries;
    let mut report = Report::new();
    match listing.end {
        None => {}
        Some(End::Damage) => {
            let items = format::count(entries.len(), "item");
            report = report.note(Tone::Bad, format!("The archive is damaged after {items}."));
        }
        Some(End::Limit) => {
            let items = format::count(entries.len(), "item");
            let text = format!("The archive has more items. The list has the first {items}.");
            report = report.note(Tone::Caution, text);
        }
        Some(End::Size) => {
            let text = "The content is too large, so the list is not complete.";
            report = report.note(Tone::Bad, text);
        }
    }
    report = warnings(report, listing, length);
    let programs = entries.iter().filter(|entry| entry.is_executable).count();
    if programs > 0 {
        let files = format::count(programs, "executable file");
        report = report.note(Tone::Plain, format!("The archive contains {files}."));
    }
    report
        .facts("Archive", facts(listing, length))
        .with(tree::tree(entries))
}

/// Adds a sentence for each danger, or one sentence for an archive without a danger.
fn warnings(mut report: Report, listing: &Listing, length: u64) -> Report {
    let entries = &listing.entries;
    let paths: Vec<_> = entries
        .iter()
        .filter(|entry| leads_out(&entry.path))
        .map(|entry| shorten(&entry.path))
        .collect();
    let links: Vec<_> = entries.iter().filter_map(outside_target).collect();
    let is_safe = paths.is_empty() && links.is_empty();
    if let Some(first) = paths.first() {
        let verb = if paths.len() == 1 { "leads" } else { "lead" };
        let paths = format::count(paths.len(), "path");
        let text = format!("{paths} {verb} out of the folder of the archive, such as {first}.");
        report = report.note(Tone::Bad, text);
    }
    if let Some(first) = links.first() {
        let verb = if links.len() == 1 { "points" } else { "point" };
        let links = format::count(links.len(), "link");
        let text = format!("{links} {verb} out of the folder of the archive, such as {first}.");
        report = report.note(Tone::Bad, text);
    }
    let size = size(entries);
    if size >= EXTREME_SIZE && size / length.max(1) >= EXTREME_RATIO {
        let times = format::number(size / length.max(1));
        let text = format!("The content is {times} times larger than the archive.");
        report = report.note(Tone::Caution, text);
    } else if let Some(entry) = entries.iter().find(|entry| is_extreme(entry)) {
        let ratio = entry.size / entry.packed.unwrap_or(1).max(1);
        let times = format::number(ratio);
        let path = shorten(&entry.path);
        let text = format!("The content of {path} is {times} times larger than in the archive.");
        report = report.note(Tone::Caution, text);
    }
    let unknown = entries
        .iter()
        .filter(|entry| entry.kind == Kind::Link(None));
    let unknown = unknown.count();
    if unknown > 0 {
        let links = format::count(unknown, "link");
        let text = format!("Kogu cannot read the target of {links}.");
        report = report.note(Tone::Caution, text);
    }
    if listing.has_equal_paths {
        let text = "Two items have the same path, so programs can unpack different files.";
        report = report.note(Tone::Caution, text);
    }
    if is_safe && unknown == 0 && listing.end.is_none() {
        let text = "All paths and links stay in the folder of the archive.";
        report = report.note(Tone::Good, text);
    }
    report
}

/// Returns the path and the target of a link that points out of the archive.
fn outside_target(entry: &Entry) -> Option<String> {
    let (target, is_out) = match &entry.kind {
        Kind::Link(Some(target)) => (target, points_out(&entry.path, target)),
        Kind::HardLink(target) => (target, leads_out(target)),
        _ => return None,
    };
    is_out.then(|| format!("{} → {}", shorten(&entry.path), shorten(target)))
}

fn is_extreme(entry: &Entry) -> bool {
    let packed = entry.packed.unwrap_or(u64::MAX).max(1);
    entry.size >= EXTREME_SIZE && entry.size / packed >= EXTREME_RATIO
}

fn size(entries: &[Entry]) -> u64 {
    let sizes = entries.iter().map(|entry| entry.size);
    sizes.fold(0, u64::saturating_add)
}

fn facts(listing: &Listing, length: u64) -> Vec<Fact> {
    let entries = &listing.entries;
    let count = |kind: Kind| entries.iter().filter(|entry| entry.kind == kind).count();
    let (files, folders) = (count(Kind::File), count(Kind::Folder));
    let encrypted = entries.iter().filter(|entry| entry.is_encrypted).count();
    let size = size(entries);
    let mut facts = vec![
        Fact::new("Format", listing.format),
        Fact::new("Files", format::number(files as u64)),
        Fact::new("Folders", format::number(folders as u64)),
        Fact::new("Size of the archive", format::bytes(length)),
        Fact::new("Size of the content", format::bytes(size)),
    ];
    if size > 0 {
        let share = length as f64 / size as f64 * 100.0;
        facts.push(Fact::new("Compressed to", format!("{share:.1}%")).note("of the content"));
    }
    facts.push(if encrypted == 0 {
        Fact::new("Encryption", "None")
    } else {
        let encrypted = format::number(encrypted as u64);
        Fact::new(
            "Encryption",
            format!("{encrypted} of {}", format::count(files, "file")),
        )
    });
    if let Some(encoding) = listing.encoding {
        facts.push(Fact::new("Encoding of the names", encoding).note("detected"));
    }
    facts
}
