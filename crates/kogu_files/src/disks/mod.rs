//! The tool that shows the disks.

mod source;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use kogu_tool::{
    Cell, Column, Control, Field, Group, Info, Input, Meter, Note, Problem, Report, Table, Tone,
    Tool, Trigger, format,
};

static INFO: Info = Info {
    id: "disks",
    name: "Disks",
    summary: "Show the disks and volumes of your Mac",
    group: Group::Files,
    keywords: &[
        "disk",
        "volume",
        "drive",
        "free space",
        "apfs",
        "encrypted",
        "capacity",
    ],
    icon: "hard-drive",
    contacts: None,
};

/// The part of a volume that must be available. macOS needs space for updates and for
/// the memory of apps.
const LOW_SHARE: f64 = 0.1;

/// A mounted volume. A value that macOS does not know is empty.
#[derive(Clone, Debug)]
struct Volume {
    name: String,
    place: PathBuf,
    /// The file system, such as `APFS`.
    format: String,
    /// The device, such as `disk3s1`, or the address of the server.
    device: String,
    /// The size in bytes. The volumes in an APFS container have the size of the container.
    size: Option<u64>,
    /// The free space in bytes.
    free: Option<u64>,
    /// The space that macOS can make free, in bytes.
    purgeable: Option<u64>,
    is_encrypted: Option<bool>,
    is_read_only: Option<bool>,
    /// Whether the Finder hides the volume.
    is_hidden: bool,
}

/// Shows the disks and volumes.
#[derive(Debug)]
pub struct Disks {
    volumes: fn() -> Result<Vec<Volume>, Problem>,
}

impl Default for Disks {
    fn default() -> Self {
        Self {
            volumes: source::volumes,
        }
    }
}

impl Tool for Disks {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn fields(&self, _: &Input) -> Vec<Field> {
        vec![
            Field::switch("shows_system", "Show system volumes", false)
                .help("The Finder hides the volumes that macOS uses for itself."),
        ]
    }

    fn trigger(&self, _: &Input) -> Trigger {
        Trigger::Again { label: "Refresh" }
    }

    fn run(&self, input: &Input, _: &Control) -> Result<Report, Problem> {
        let mut volumes = (self.volumes)()?;
        volumes.retain(|volume| !volume.is_hidden || input.is_on("shows_system"));
        Ok(report(volumes))
    }
}

impl Volume {
    fn is_startup(&self) -> bool {
        self.place == Path::new("/")
    }

    fn used(&self) -> Option<u64> {
        Some(self.size?.saturating_sub(self.free?))
    }

    /// Returns whether the user must make space. macOS cares for its own volumes.
    fn is_low(&self) -> bool {
        let (Some(size), Some(free)) = (self.size, self.free) else {
            return false;
        };
        let available = free.saturating_add(self.purgeable.unwrap_or(0));
        let is_writable = !self.is_hidden && self.is_read_only != Some(true);
        is_writable && (available as f64) < size as f64 * LOW_SHARE
    }

    /// Returns the part of the disk that the volume shares with other volumes. The volumes
    /// `disk3s1` and `disk3s5` are in the APFS container `disk3`.
    fn container(&self) -> &str {
        if !self.is_apfs() {
            return &self.device;
        }
        let name = self.device.trim_start_matches("/dev/");
        let digits = name.trim_start_matches("disk");
        let end = digits.find(|c: char| !c.is_ascii_digit());
        let end = end.map_or(name.len(), |end| name.len() - digits.len() + end);
        &name[..end]
    }

    fn is_apfs(&self) -> bool {
        self.format.starts_with("APFS")
    }

    fn row(&self) -> Vec<Cell> {
        let size = |size: Option<u64>| {
            size.map_or_else(Cell::default, |size| {
                Cell::ordered(format::bytes(size), size as f64)
            })
        };
        let switch = |is_on: Option<bool>| match is_on {
            Some(true) => "Yes",
            Some(false) => "No",
            None => "Unknown",
        };
        let free = size(self.free);
        vec![
            self.name.as_str().into(),
            self.place.display().to_string().into(),
            self.format.as_str().into(),
            size(self.size),
            size(self.used()),
            if self.is_low() {
                free.tone(Tone::Caution)
            } else {
                free
            },
            size(self.purgeable),
            switch(self.is_encrypted).into(),
            switch(self.is_read_only).into(),
        ]
    }
}

fn report(mut volumes: Vec<Volume>) -> Report {
    volumes.sort_by_cached_key(|volume| {
        let name = volume.name.to_lowercase();
        (!volume.is_startup(), volume.is_hidden, name)
    });
    let containers = containers(&volumes);
    let mut report = Report::new();
    for volumes in &containers {
        let volume = volumes[0];
        let Some(free) = volume.free.map(format::bytes) else {
            continue;
        };
        let name = &volume.name;
        if volume.is_low() {
            let text = format!("{name} has only {free} of free space.");
            report = report.note(Tone::Caution, text);
        } else if volume.is_startup() {
            report = report.note(Tone::Plain, format!("{name} has {free} of free space."));
        }
    }
    if report.parts.is_empty() {
        let count = format::count(volumes.len(), "volume");
        report = report.note(Tone::Plain, format!("The Mac has {count}."));
    }
    for volumes in &containers {
        if let Some(meter) = meter(volumes) {
            report.push(meter);
        }
    }
    report.push(Table {
        title: "Volumes".to_owned(),
        columns: vec![
            Column::new("Name"),
            Column::code("Place"),
            Column::new("Format"),
            Column::number("Size"),
            Column::number("Used"),
            Column::number("Free"),
            Column::number("Purgeable"),
            Column::new("Encrypted"),
            Column::new("Read-only"),
        ],
        rows: volumes.iter().map(Volume::row).collect(),
    });
    if volumes.iter().any(Volume::is_apfs) {
        report.push(Note {
            tone: Tone::Plain,
            text: "APFS volumes on one disk share their space. The used space of such a volume \
                   includes all volumes that share it."
                .to_owned(),
        });
    }
    report
}

/// Returns the volumes in groups that share their space, in the order of the volumes.
fn containers(volumes: &[Volume]) -> Vec<Vec<&Volume>> {
    let mut containers: Vec<Vec<&Volume>> = Vec::new();
    for volume in volumes {
        let container = volume.container();
        let known = containers
            .iter_mut()
            .find(|volumes| !container.is_empty() && volumes[0].container() == container);
        match known {
            Some(volumes) => volumes.push(volume),
            None => containers.push(vec![volume]),
        }
    }
    containers
}

fn meter(volumes: &[&Volume]) -> Option<Meter> {
    let volume = volumes[0];
    let (size, used) = (volume.size?, volume.used()?);
    let names: Vec<_> = volumes.iter().map(|volume| volume.name.as_str()).collect();
    Some(Meter {
        title: names.join(", "),
        share: (used as f64 / size as f64) as f32,
        value: format!("{} of {}", format::bytes(used), format::bytes(size)),
        tone: if volume.is_low() {
            Tone::Caution
        } else {
            Tone::Plain
        },
    })
}
