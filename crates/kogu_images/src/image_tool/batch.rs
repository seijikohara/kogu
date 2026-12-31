//! The result for several images.

use std::{
    collections::HashSet,
    io::{Cursor, Write as _},
    path::{Path, PathBuf},
};

use kogu_tool::{Cell, Column, Control, Download, Problem, Progress, Report, Table, Tone, format};
use unicode_normalization::UnicodeNormalization as _;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use super::{
    convert::{self, Converted, Location, Options},
    read,
    single::change,
};
use crate::picture::dimensions;

/// The longest archive, in bytes. It stays in the memory until the user saves it.
const ARCHIVE_LIMIT: usize = 1_000_000_000;

#[derive(Default)]
struct Summary {
    converted: usize,
    failed: usize,
    with_location: usize,
    old_bytes: usize,
    new_bytes: usize,
}

pub fn run(paths: &[PathBuf], options: &Options, control: &Control) -> Result<Report, Problem> {
    let unwritable =
        |_| Problem::new("Kogu cannot write the archive.").hint("Choose fewer images.");
    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    // The new files are already compressed.
    let settings = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let mut names = HashSet::new();
    let mut rows = Vec::with_capacity(paths.len());
    let mut summary = Summary::default();
    for (index, path) in paths.iter().enumerate() {
        control.check()?;
        let images = format::count(paths.len(), "image");
        control.report(Progress {
            done: index as u64,
            total: Some(paths.len() as u64),
            text: format!("{index} of {images}"),
        });
        let name = format::file_name(path);
        let result = read(path).and_then(|content| {
            let converted = convert::convert(&name, &content, options, control)?;
            if summary.new_bytes + converted.content.len() > ARCHIVE_LIMIT {
                let limit = format::bytes(ARCHIVE_LIMIT as u64);
                let message = format!("The new images together are larger than {limit}.");
                return Err(Problem::new(message));
            }
            Ok((content.len(), converted))
        });
        match result {
            Ok((old_bytes, converted)) => {
                let new_name = unique_name(path, &converted, &mut names);
                archive
                    .start_file(&new_name, settings)
                    .map_err(unwritable)?;
                let written = archive.write_all(&converted.content);
                written.map_err(|error| unwritable(error.into()))?;
                summary.converted += 1;
                summary.old_bytes += old_bytes;
                summary.new_bytes += converted.content.len();
                if converted.location != Location::Missing {
                    summary.with_location += 1;
                }
                rows.push(row(name, old_bytes, &converted));
            }
            Err(problem) if problem.is_canceled() => return Err(problem),
            Err(problem) => {
                summary.failed += 1;
                let mut row = vec![Cell::from(name)];
                row.resize(5, Cell::default());
                row.push(Cell::from(problem.message).tone(Tone::Bad));
                rows.push(row);
            }
        }
    }

    let mut report = summary.report(options);
    if summary.converted > 0 {
        let content = archive.finish().map_err(unwritable)?.into_inner();
        report.push(Download {
            file_name: "images.zip".to_owned(),
            detail: format!(
                "ZIP, {}, {}",
                format::count(summary.converted, "image"),
                format::bytes(content.len() as u64)
            ),
            content: content.into(),
        });
    }
    report.push(Table {
        title: "Images".to_owned(),
        columns: vec![
            Column::new("Name"),
            Column::new("New dimensions"),
            Column::number("Before"),
            Column::number("After"),
            Column::number("Change"),
            Column::new("Notes"),
        ],
        rows,
    });
    Ok(report)
}

fn row(name: String, old_bytes: usize, converted: &Converted) -> Vec<Cell> {
    let new_bytes = converted.content.len();
    let (width, height) = converted.size;
    let bytes = |bytes: usize| Cell::ordered(format::bytes(bytes as u64), bytes as f64);
    let notes = converted.notes.iter();
    let cautions: Vec<_> = notes
        .filter(|(tone, _)| *tone == Tone::Caution)
        .map(|(_, text)| text.as_str())
        .collect();
    vec![
        name.into(),
        Cell::ordered(
            dimensions(width, height),
            f64::from(width) * f64::from(height),
        ),
        bytes(old_bytes),
        bytes(new_bytes),
        Cell::ordered(
            change(old_bytes, new_bytes),
            new_bytes as f64 / old_bytes.max(1) as f64,
        ),
        if cautions.is_empty() {
            Cell::default()
        } else {
            Cell::from(cautions.join(" ")).tone(Tone::Caution)
        },
    ]
}

/// Returns the form of a name that all names of the same file have. macOS ignores the case,
/// and it ignores whether an accent is a character of its own.
fn comparable(name: &str) -> String {
    let name: String = name.nfd().collect();
    // Some letters have several small forms, but only one capital form.
    name.to_uppercase().to_lowercase().nfd().collect()
}

/// Returns a name that no other file in the archive has.
fn unique_name(path: &Path, converted: &Converted, names: &mut HashSet<String>) -> String {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let stem: String = stem.nfc().collect();
    let extension = converted.target.extension();
    let mut name = format!("{stem}.{extension}");
    let mut number = 2;
    while !names.insert(comparable(&name)) {
        name = format!("{stem} {number}.{extension}");
        number += 1;
    }
    name
}

impl Summary {
    fn report(&self, options: &Options) -> Report {
        let mut report = Report::new();
        if self.failed > 0 {
            let images = format::count(self.failed, "image");
            let text = format!("Kogu did not convert {images}. The table shows the reasons.");
            report = report.note(Tone::Bad, text);
        }
        if self.converted > 0 {
            let text = format!(
                "The {} have {} instead of {}.",
                format::count(self.converted, "new image"),
                format::bytes(self.new_bytes as u64),
                format::bytes(self.old_bytes as u64),
            );
            let text = text.replacen("1 new image have", "new image has", 1);
            report = report.note(Tone::Plain, text);
        }
        if self.with_location > 0 {
            let originals = format::count(self.with_location, "original");
            let verb = if self.with_location == 1 {
                "contains"
            } else {
                "contain"
            };
            let removed = if options.removes_metadata {
                " The new files do not."
            } else {
                ""
            };
            let text = format!("{originals} {verb} the location of the camera.{removed}");
            report = report.note(Tone::Caution, text);
        }
        report
    }
}
