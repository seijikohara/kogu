use std::{fs, path::Path};

use kogu_tool::{Input, Meter, Part, Problem, Report, Table, Tone, testing};
use objc2_foundation::{NSString, NSURL};

use super::{Disks, Volume, source};

const GB: u64 = 1_000_000_000;

fn volume(name: &str, place: &str, device: &str) -> Volume {
    Volume {
        name: name.to_owned(),
        place: place.into(),
        format: "APFS".to_owned(),
        device: device.to_owned(),
        size: Some(1000 * GB),
        free: Some(400 * GB),
        purgeable: Some(50 * GB),
        is_encrypted: Some(true),
        is_read_only: Some(false),
        is_hidden: false,
    }
}

/// Invented volumes. The tests do not read the disks of the user.
#[allow(clippy::unnecessary_wraps, reason = "The type is the one of the tool.")]
fn invented() -> Result<Vec<Volume>, Problem> {
    Ok(vec![
        Volume {
            is_hidden: true,
            ..volume("VM", "/System/Volumes/VM", "disk3s6")
        },
        Volume {
            format: "ExFAT".to_owned(),
            size: Some(64 * GB),
            free: Some(2 * GB),
            purgeable: None,
            is_encrypted: Some(false),
            ..volume("Card", "/Volumes/Card", "disk5s1")
        },
        Volume {
            format: "HFS+".to_owned(),
            size: Some(GB),
            free: Some(0),
            purgeable: None,
            is_encrypted: None,
            is_read_only: Some(true),
            ..volume("Installer", "/Volumes/Installer", "disk6s1")
        },
        volume("Work", "/Volumes/Work", "disk3s7"),
        volume("Macintosh HD", "/", "disk3s1s1"),
        Volume {
            format: "SMB".to_owned(),
            size: None,
            free: None,
            purgeable: None,
            is_encrypted: None,
            is_read_only: None,
            ..volume("Server", "/Volumes/Server", "//server/share")
        },
    ])
}

fn run(input: Input) -> Report {
    testing::run(&Disks { volumes: invented }, input).unwrap()
}

fn table(report: &Report) -> &Table {
    let table = report.parts.iter().find_map(|part| match part {
        Part::Table(table) => Some(table),
        _ => None,
    });
    table.unwrap()
}

fn meters(report: &Report) -> Vec<&Meter> {
    let meters = report.parts.iter().filter_map(|part| match part {
        Part::Meter(meter) => Some(meter),
        _ => None,
    });
    meters.collect()
}

#[test]
fn the_tool_follows_the_rules() {
    testing::check(&[Box::new(Disks { volumes: invented })]);
}

#[test]
fn the_table_shows_the_volumes_with_the_startup_disk_first() {
    let report = run(Input::new(""));
    let rows = &table(&report).rows;
    let texts = |row: usize| -> Vec<&str> { rows[row].iter().map(|c| c.text.as_str()).collect() };
    // The values are differences of the invented sizes.
    assert_eq!(
        texts(0),
        [
            "Macintosh HD",
            "/",
            "APFS",
            "1.00 TB",
            "600.0 GB",
            "400.0 GB",
            "50.0 GB",
            "Yes",
            "No"
        ]
    );
    assert_eq!(
        texts(1),
        [
            "Card",
            "/Volumes/Card",
            "ExFAT",
            "64.0 GB",
            "62.0 GB",
            "2.00 GB",
            "",
            "No",
            "No"
        ]
    );
    assert_eq!(
        texts(3)[0..7],
        ["Server", "/Volumes/Server", "SMB", "", "", "", ""]
    );
    assert_eq!(texts(3)[7..], ["Unknown", "Unknown"]);
    assert_eq!(rows.len(), 5);
    let report = run(Input::new("").with("shows_system", true));
    assert_eq!(table(&report).rows.len(), 6);
}

#[test]
fn volumes_with_the_same_space_have_one_meter() {
    let report = run(Input::new(""));
    let meters = meters(&report);
    let titles: Vec<_> = meters.iter().map(|meter| meter.title.as_str()).collect();
    assert_eq!(titles, ["Macintosh HD, Work", "Card", "Installer"]);
    assert!((meters[0].share - 0.6).abs() < 1e-6);
    assert_eq!(meters[0].value, "600.0 GB of 1.00 TB");
    assert_eq!(meters[0].tone, Tone::Plain);
    // 2 of 64 GB are free.
    assert_eq!(meters[1].tone, Tone::Caution);
    // Nobody can write to the volume, so a missing free space is no problem.
    assert_eq!(meters[2].tone, Tone::Plain);
}

#[test]
fn the_first_sentence_names_the_free_space() {
    let report = run(Input::new(""));
    let notes: Vec<_> = report
        .parts
        .iter()
        .filter_map(|part| match part {
            Part::Note(note) => Some(note.text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(notes[0], "Macintosh HD has 400.0 GB of free space.");
    assert_eq!(notes[1], "Card has only 2.00 GB of free space.");
}

#[test]
fn the_startup_disk_has_values() {
    let volume = source::volume(&NSURL::fileURLWithPath(&NSString::from_str("/"))).unwrap();
    assert_eq!(volume.place, Path::new("/"));
    assert!(!volume.name.is_empty() && !volume.format.is_empty());
    // The size comes from the file system itself.
    let system = rustix::fs::statfs("/").unwrap();
    assert_eq!(
        volume.size,
        Some(system.f_blocks * u64::from(system.f_bsize))
    );
    assert!(volume.free.unwrap() <= volume.size.unwrap());
    assert!(volume.device.starts_with("disk"), "{volume:?}");
    assert!(fs::metadata(Path::new("/dev").join(&volume.device)).is_ok());
}
