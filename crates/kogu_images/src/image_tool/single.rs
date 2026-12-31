//! The result for one image.

use std::path::Path;

use image::metadata::Orientation;
use kogu_tool::{Control, Download, Fact, Picture, Problem, Report, Tone, format};

use super::{
    convert::{self, Converted, Location, Metadata, Options, Profile},
    read,
    target::Target,
    write,
};
use crate::picture::dimensions;

pub fn run(path: &Path, options: &Options, control: &Control) -> Result<Report, Problem> {
    let content = read(path)?;
    control.check()?;
    let name = format::file_name(path);
    let converted = convert::convert(&name, &content, options, control)?;
    Ok(report(path, content.len(), options, converted))
}

fn report(path: &Path, old_bytes: usize, options: &Options, converted: Converted) -> Report {
    let mut report = Report::new();
    for (tone, text) in &converted.notes {
        report = report.note(*tone, text);
    }
    if let Some(text) = location_note(&converted) {
        report = report.note(Tone::Caution, text);
    }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let file_name = format!("{stem}.{}", converted.target.extension());
    let (picture, picture_name) = match &converted.preview {
        Some(preview) => (preview.as_slice().into(), format!("{stem}-preview.png")),
        None => (converted.content.clone(), file_name.clone()),
    };
    report.push(Picture {
        title: "New image".to_owned(),
        content: picture,
        file_name: picture_name,
    });
    let detail = format!(
        "{}, {}",
        converted.target.name(),
        size_text(&converted, options)
    );
    report.push(facts(old_bytes, options, &converted, &detail));
    report.push(Download {
        file_name,
        content: converted.content.clone(),
        detail,
    });
    if let Some(table) = converted.camera.as_ref().and_then(|camera| camera.table()) {
        report.push(table);
    }
    report
}

fn location_note(converted: &Converted) -> Option<&'static str> {
    match converted.location {
        Location::Missing => None,
        Location::Kept => Some("The new file contains the location of the camera."),
        Location::Removed => {
            Some("The original contains the location of the camera. The new file does not.")
        }
    }
}

fn size_text(converted: &Converted, options: &Options) -> String {
    let (width, height) = converted.size;
    if converted.target == Target::Ico && options.wish == Default::default() {
        let sides = write::icon_sides(width, height);
        let sides: Vec<_> = sides.iter().map(u32::to_string).collect();
        return format!("{} pixels", sides.join(", "));
    }
    dimensions(width, height)
}

fn facts(
    old_bytes: usize,
    options: &Options,
    converted: &Converted,
    detail: &str,
) -> kogu_tool::Facts {
    let size = detail.split_once(", ").map_or("", |(_, size)| size);
    let (old_width, old_height) = converted.old_size;
    let mut dimensions_fact = Fact::new("Dimensions", size);
    let old_size = dimensions(old_width, old_height);
    if size != old_size {
        dimensions_fact = dimensions_fact.note(format!("Before: {old_size}"));
    }
    let mut format_fact = Fact::new("Format", converted.target.name());
    if converted.old_format != converted.target.name() {
        format_fact = format_fact.note(format!("Before: {}", converted.old_format));
    }
    let new_bytes = converted.content.len();
    let mut facts = vec![
        dimensions_fact,
        Fact::new("Size", format::bytes(new_bytes as u64)).note(format!(
            "Before: {}, {}",
            format::bytes(old_bytes as u64),
            change(old_bytes, new_bytes)
        )),
        format_fact,
    ];
    if converted.target == Target::WebP && options.quality >= write::LOSSLESS_QUALITY {
        facts.push(Fact::new("Compression", "Without loss"));
    }
    if converted.frames > 1 {
        let images = format::count(converted.frames, "image");
        facts.push(Fact::new("Animation", images));
    }
    facts.push(Fact::new("Original colors", &converted.old_color));
    if let Some(profile) = &converted.profile {
        let fact = |value| Fact::new("Color profile", value);
        facts.push(match profile {
            Profile::Kept(name) => fact(name.as_str()),
            Profile::Converted(name) => fact("sRGB").note(format!("Converted from {name}")),
            Profile::Unusable => fact("None").note("The new file has no color profile"),
        });
    }
    if let Some(text) = orientation_text(converted.orientation) {
        facts.push(Fact::new("Orientation", "Upright").note(text));
    }
    facts.push(Fact::new(
        "Metadata",
        match converted.metadata {
            Metadata::Missing => "None",
            Metadata::Removed => "Removed",
            Metadata::PartlyKept => "Partly kept",
            Metadata::Kept => "Kept",
        },
    ));
    kogu_tool::Facts {
        title: "Result".to_owned(),
        facts,
    }
}

/// Returns the difference of two sizes, such as `75% smaller`.
pub fn change(old: usize, new: usize) -> String {
    let (old, new) = (old as f64, new as f64);
    if old == 0. {
        return "larger".to_owned();
    }
    let percent = ((new - old) / old * 100.).round();
    if percent < 0. {
        format!("{}% smaller", -percent)
    } else if percent > 0. {
        format!("{percent}% larger")
    } else {
        "the same size".to_owned()
    }
}

/// Describes the change of the pixels. The camera only wrote the orientation as a number.
fn orientation_text(orientation: Orientation) -> Option<&'static str> {
    Some(match orientation {
        Orientation::NoTransforms => return None,
        Orientation::Rotate90 => "Rotated by 90° clockwise",
        Orientation::Rotate180 => "Rotated by 180°",
        Orientation::Rotate270 => "Rotated by 90° counterclockwise",
        Orientation::FlipHorizontal => "Mirrored from left to right",
        Orientation::FlipVertical => "Mirrored from top to bottom",
        Orientation::Rotate90FlipH => "Rotated by 90° clockwise and mirrored",
        Orientation::Rotate270FlipH => "Rotated by 90° counterclockwise and mirrored",
    })
}
