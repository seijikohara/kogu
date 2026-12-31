//! The tool that shows the type and the details of a file.

mod attributes;
mod macho;
#[cfg(test)]
mod tests;
mod text;

use std::{
    fs::{self, File, Metadata},
    io::Read as _,
    os::unix::fs::MetadataExt as _,
    path::Path,
};

use jiff::tz::TimeZone;
use kogu_tool::{
    Bytes, Clip, Confidence, Control, Fact, Field, Group, Info, Input, Language, Problem,
    Recognition, Report, Text, Tone, Tool, Wants, format, is_cloud_only,
};

use crate::{disk, kind};
use attributes::Attributes;

static INFO: Info = Info {
    id: "file-inspector",
    name: "File Inspector",
    summary: "Find the type and the details of a file",
    group: Group::Files,
    keywords: &[
        "file type",
        "magic bytes",
        "metadata",
        "permissions",
        "quarantine",
        "strings",
    ],
    icon: "file-search",
    contacts: None,
};

/// The number of bytes that the tool uses for the type and for the encoding.
const HEAD: u64 = 1 << 20;
/// The number of bytes that the start page reads.
const RECOGNIZED_HEAD: u64 = 65_536;
/// The number of bytes in the result.
const BYTES_SHOWN: usize = 1024;
/// The number of texts in the result.
const STRINGS_SHOWN: usize = 2000;
/// The number of bytes that the tool searches for texts. The search needs less than a
/// second.
const STRINGS_LENGTH: u64 = 64_000_000;
const BINARY: &str = "Binary data";

/// Shows the type and the details of a file.
#[derive(Debug)]
pub struct FileInspector;

impl Tool for FileInspector {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn fields(&self, _: &Input) -> Vec<Field> {
        vec![Field::paths("source", "File", Wants::File)]
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        control.check()?;
        let path = input.paths("source").first();
        let path = path.ok_or_else(|| Problem::new("There is no file."))?;
        inspect(path, &TimeZone::system(), control)
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Paths([path]) = clip else {
            return None;
        };
        let (target, metadata) = disk::file(path).ok()?;
        let size = format::bytes(metadata.len());
        let name = if is_cloud_only(&metadata) {
            "File not on this Mac"
        } else {
            let (_, head) = head(&target, RECOGNIZED_HEAD).ok()?;
            kind::of(&head).map_or("File", |kind| kind.name)
        };
        let input = Input::new("").with("source", vec![path.clone()]);
        let description = format!("{name}, {size}");
        Some(Recognition::new(Confidence::Possible, description, input))
    }
}

/// Opens a file, and reads its first bytes.
fn head(path: &Path, length: u64) -> Result<(File, Vec<u8>), Problem> {
    let unreadable = |error| Problem::unreadable(path, &error);
    let (file, _) = disk::open(path).map_err(unreadable)?;
    let mut head = Vec::new();
    let mut start = (&file).take(length);
    start.read_to_end(&mut head).map_err(unreadable)?;
    Ok((file, head))
}

fn inspect(path: &Path, zone: &TimeZone, control: &Control) -> Result<Report, Problem> {
    let (target, metadata) = disk::file(path)?;
    let attributes = Attributes::read(&target);
    let mut report = Report::new();
    let mut facts = Vec::new();
    let mut content = Report::new();
    if is_cloud_only(&metadata) {
        report = report.note(
            Tone::Caution,
            "The contents of the file are not on this Mac, so Kogu did not read them. Download \
             the file in the Finder first.",
        );
    } else {
        let (file, head) = head(&target, HEAD)?;
        let details = Details::new(&file, &head, metadata.len());
        if let Some(caution) = details.caution(path) {
            report = report.note(Tone::Caution, caution);
        }
        facts.extend(details.facts(path, &target));
        content = details.content(&file, &head, control)?;
    }
    facts.extend(file_facts(path, &target, &metadata, zone));
    if let Ok(attributes) = &attributes {
        facts.extend(origin_facts(attributes, zone));
    }
    report = report.facts("File", facts);
    match attributes.map(|attributes| attributes.table()) {
        Ok(Some(table)) => report.push(table),
        Ok(None) => {}
        Err(_) => {
            report = report.note(
                Tone::Caution,
                "macOS did not let Kogu read the extended attributes.",
            );
        }
    }
    report.parts.append(&mut content.parts);
    Ok(report)
}

/// The type of the content.
struct Details {
    kind: Option<kind::Kind>,
    text: Option<text::Description>,
    program: Option<macho::Program>,
    is_empty: bool,
    is_head: bool,
}

impl Details {
    fn new(file: &File, head: &[u8], length: u64) -> Self {
        let kind = kind::of(head);
        let is_head = head.len() as u64 != length;
        Self {
            kind,
            text: kind
                .is_none()
                .then(|| text::describe(head, !is_head))
                .flatten(),
            program: (kind == Some(kind::MACH_O))
                .then(|| macho::read(file))
                .flatten(),
            is_empty: head.is_empty(),
            is_head,
        }
    }

    fn name(&self) -> &'static str {
        match (self.kind, &self.text) {
            (Some(kind), _) => kind.name,
            (None, Some(_)) => "Text",
            (None, None) if self.is_empty => "Empty file",
            (None, None) => BINARY,
        }
    }

    /// Returns a sentence if the extension belongs to another type. An unknown extension
    /// and a type with many extensions give no sentence.
    fn caution(&self, path: &Path) -> Option<String> {
        let extension = path.extension()?.to_string_lossy();
        let lowercase = extension.to_lowercase();
        let is_expected = match self.kind {
            Some(kind) => kind.extensions.contains(&lowercase.as_str()),
            None => self.is_empty,
        };
        (!is_expected && kind::has_signature(&lowercase)).then(|| {
            let name = self.name();
            format!("The type of the content is {name}, but the extension is .{extension}.")
        })
    }

    fn facts(&self, path: &Path, target: &Path) -> Vec<Fact> {
        let mut facts = vec![Fact::new("Type", self.name())];
        if let (None, Some(kind)) = (path.extension(), self.kind)
            && kind != kind::MACH_O
        {
            facts[0].note = format!("The usual extension is .{}", kind.extensions[0]);
        }
        if self.kind.is_some_and(|kind| kind.name.ends_with("image"))
            && let Ok(size) = imagesize::size(target)
        {
            let pixels = format!("{} × {}", size.width, size.height);
            facts.push(Fact::new("Pixels", pixels));
        }
        if let Some(program) = &self.program {
            facts.push(Fact::new("Content", program.content));
            facts.push(Fact::new("Processors", program.processors.join(", ")));
        }
        if let Some(text) = &self.text {
            let ends = Fact::new("Line ends", text.ends.as_str());
            facts.push(Fact::new("Text encoding", text.encoding.as_str()));
            facts.push(if self.is_head {
                ends.note(format!("in the first {}", format::bytes(HEAD)))
            } else {
                ends
            });
        }
        facts
    }

    /// Returns the first bytes, and the texts of a file that is no text.
    fn content(&self, file: &File, head: &[u8], control: &Control) -> Result<Report, Problem> {
        let mut report = Report::new();
        if self.is_empty {
            return Ok(report);
        }
        let shown = &head[..head.len().min(BYTES_SHOWN)];
        report.push(Bytes {
            title: if shown.len() < head.len() {
                format!("First {}", format::count(shown.len(), "byte"))
            } else {
                "Content".to_owned()
            },
            content: shown.into(),
            start: 0,
        });
        if self.text.is_some() {
            return Ok(report);
        }
        // The position of the file is after the first bytes.
        let strings = std::io::Seek::rewind(&mut &*file)
            .and_then(|()| text::strings(file, STRINGS_SHOWN, STRINGS_LENGTH, control));
        control.check()?;
        let Ok(strings) = strings else {
            return Ok(report.note(Tone::Caution, "Kogu could not read the complete file."));
        };
        if strings.texts.is_empty() {
            return Ok(report);
        }
        if strings.is_incomplete {
            report = report.note(
                Tone::Plain,
                format!(
                    "The list has the first {} of the file.",
                    format::count(strings.texts.len(), "string")
                ),
            );
        }
        let texts = strings.texts.join("\n");
        Ok(report.with(Text::new("Strings", texts, Language::Plain, "strings")))
    }
}

/// Returns the information of the file system.
fn file_facts(path: &Path, target: &Path, metadata: &Metadata, zone: &TimeZone) -> Vec<Fact> {
    let size = Fact::new("Size", format::bytes(metadata.len()));
    let size = if metadata.len() < 1000 {
        size
    } else {
        size.note(format!("{} bytes", format::number(metadata.len())))
    };
    let mut facts = vec![
        size,
        Fact::new("Space on the disk", format::bytes(disk::used(metadata))),
    ];
    if fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_symlink()) {
        facts.push(Fact::new("Link to", target.display().to_string()));
    }
    let times = [
        ("Created", metadata.created()),
        ("Changed", metadata.modified()),
        ("Opened", metadata.accessed()),
    ];
    for (name, time) in times {
        if let Ok(time) = time {
            facts.push(Fact::new(name, disk::date(time, zone)));
        }
    }
    let user = uzers::get_user_by_uid(metadata.uid());
    let user = user.map(|user| user.name().to_string_lossy().into_owned());
    let group = uzers::get_group_by_gid(metadata.gid());
    let group = group.map(|group| group.name().to_string_lossy().into_owned());
    let mode = metadata.mode() & 0o7777;
    facts.extend([
        Fact::new("Permissions", permissions(mode)).note(format!("{mode:03o}")),
        Fact::new("Owner", user.unwrap_or_else(|| metadata.uid().to_string())),
        Fact::new("Group", group.unwrap_or_else(|| metadata.gid().to_string())),
        Fact::new("Names", metadata.nlink().to_string()).note("hard links"),
    ]);
    facts
}

/// Returns the permissions in the form of the program `ls`.
fn permissions(mode: u32) -> String {
    let mut text = String::with_capacity(9);
    // The owner, the group, and all others have three bits, and one special bit each.
    for (shift, special, letter) in [(6, 0o4000, 's'), (3, 0o2000, 's'), (0, 0o1000, 't')] {
        let bits = mode >> shift;
        text.push(if bits & 4 != 0 { 'r' } else { '-' });
        text.push(if bits & 2 != 0 { 'w' } else { '-' });
        text.push(match (mode & special != 0, bits & 1 != 0) {
            (true, true) => letter,
            (true, false) => letter.to_ascii_uppercase(),
            (false, true) => 'x',
            (false, false) => '-',
        });
    }
    text
}

fn origin_facts(attributes: &Attributes, zone: &TimeZone) -> Vec<Fact> {
    let mut facts = Vec::new();
    if let Some(quarantine) = attributes.quarantine() {
        let fact = Fact::new("Quarantine", quarantine.program);
        facts.push(match quarantine.time {
            Some(time) => fact.note(format!("since {}", disk::date(time, zone))),
            None => fact,
        });
    }
    let names = ["Downloaded from", "Page of the download"];
    for (name, address) in names.into_iter().zip(attributes.origin()) {
        facts.push(Fact::new(name, address));
    }
    facts
}
