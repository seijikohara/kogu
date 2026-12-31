//! The tool for images.

mod batch;
mod camera;
mod convert;
mod motion;
mod preview;
mod resize;
mod single;
mod target;
#[cfg(test)]
mod tests;
mod write;
mod xmp;

use std::{
    borrow::Cow,
    fs::{self, File, Metadata},
    io::{BufReader, Read as _, Seek as _, SeekFrom},
    path::{Path, PathBuf},
};

use image::ImageReader;
use kogu_tool::{
    Clip, Confidence, Content, Control, Field, Group, Info, Input, Problem, Recognition, Report,
    Tool, Trigger, Wants, format,
};

use self::{
    convert::Options,
    resize::{Fit, Wish},
    target::Target,
};
use crate::picture;

/// The number of files in one conversion.
const FILES_LIMIT: usize = 200;
/// The longest file that the tool converts without a click, in bytes.
const LIVE_LIMIT: u64 = 20_000_000;
/// The longest file for a new AVIF without a click, in bytes. The encoder needs about a
/// second for a million pixels, and a photo of that size has some 200 KB.
const LIVE_AVIF_LIMIT: u64 = 200_000;
/// The part of a file that contains its format.
const START_BYTES: u64 = 64;
/// The largest number for a side. A JPEG allows no more pixels.
const SIDE_LIMIT: i64 = 65_535;
/// The first quality. Most images have no visible change.
const QUALITY: i64 = 80;

static INFO: Info = Info {
    id: "image",
    name: "Image",
    summary: "Convert, resize, and clean images",
    group: Group::Files,
    keywords: &[
        "png", "jpeg", "jpg", "webp", "avif", "heic", "gif", "tiff", "bmp", "resize", "crop",
        "compress", "exif", "gps", "metadata", "favicon", "icon",
    ],
    icon: "image",
    contacts: None,
};

/// Converts, resizes, and cleans images.
pub struct Image;

impl Tool for Image {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn fields(&self, input: &Input) -> Vec<Field> {
        let mut fields = vec![
            Field::paths("source", "Images", Wants::Files).or_picture(),
            Field::choice("to", "Format", target::CHOICES),
        ];
        if has_quality(input) {
            let quality = Field::number("quality", "Quality", QUALITY, 1, 100);
            fields.push(quality.help("100 writes a WebP without loss."));
        }
        let side = |id, label| Field::number(id, label, 0, 0, SIDE_LIMIT);
        fields.push(side("width", "Width").help("In pixels. 0 follows from the height."));
        fields.push(side("height", "Height").help("In pixels. 0 follows from the width."));
        // The proportions decide the other side if one side is missing.
        if input.number("width") > 0 && input.number("height") > 0 {
            fields.push(Field::choice("fit", "Fit", Fit::CHOICES));
        }
        let removes = Field::switch("removes_metadata", "Remove metadata", true);
        fields.push(removes.help("Removes the camera, the date, and the location."));
        fields
    }

    fn trigger(&self, input: &Input) -> Trigger {
        let limit = if input.choice("to") == "avif" {
            LIVE_AVIF_LIMIT
        } else {
            LIVE_LIMIT
        };
        let is_live = match (input.picture("source"), input.paths("source")) {
            (Some(content), _) => content.len() as u64 <= limit,
            (None, []) => true,
            (None, [path]) => fs::metadata(path).is_ok_and(|file| file.len() <= limit),
            (None, _) => false,
        };
        if is_live {
            Trigger::Live
        } else {
            Trigger::Request { label: "Convert" }
        }
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        let options = options(input);
        if let Some(content) = input.picture("source") {
            return single::run(Original::of_picture(content)?, &options, control);
        }
        match input.paths("source") {
            [path] => single::run(Original::of_file(path)?, &options, control),
            paths if paths.len() > FILES_LIMIT => {
                Err(Problem::new("The list contains too many images.")
                    .hint(format!("Choose {FILES_LIMIT} images or fewer."))
                    .in_field("source"))
            }
            paths => batch::run(paths, &options, control),
        }
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let (description, input) = match clip {
            Clip::Text(_) => return None,
            Clip::Paths(paths) => (
                describe_files(paths)?,
                Input::new("").with("source", paths.to_vec()),
            ),
            Clip::Picture(content) => {
                let format = picture::format_name(content)?;
                (
                    format!("{format} image"),
                    Input::new("").with("source", content.clone()),
                )
            }
        };
        Some(Recognition::new(Confidence::Likely, description, input))
    }
}

/// An image that the tool converts alone.
struct Original<'a> {
    /// The name at the start of a sentence.
    name: String,
    /// The name of the new file without its extension.
    stem: String,
    content: Cow<'a, [u8]>,
}

impl<'a> Original<'a> {
    fn of_file(path: &Path) -> Result<Self, Problem> {
        let stem = path.file_stem().unwrap_or_default();
        Ok(Self {
            name: format::file_name(path),
            stem: stem.to_string_lossy().into_owned(),
            content: read(path)?.into(),
        })
    }

    fn of_picture(content: &'a [u8]) -> Result<Self, Problem> {
        picture::check_length(content.len())?;
        Ok(Self {
            name: picture::UNNAMED.to_owned(),
            stem: "image".to_owned(),
            content: content.into(),
        })
    }
}

/// Returns whether the new file has a quality. The names of the files decide if the format
/// stays, because the function must not read the files.
fn has_quality(input: &Input) -> bool {
    if let Some(target) = Target::from_choice(input.choice("to")) {
        return target.has_quality();
    }
    if let Some(content) = input.picture("source") {
        // The first bytes contain the format.
        let name = picture::format_name(content).unwrap_or_default();
        let kept = Target::from_source(picture::known_format(content), name);
        return kept.is_none_or(Target::has_quality);
    }
    const LOSSLESS: &[&str] = &["png", "gif", "tif", "tiff", "bmp", "ico"];
    let is_lossless = |path: &PathBuf| {
        let extension = path.extension().and_then(|extension| extension.to_str());
        extension.is_some_and(|extension| {
            let mut known = LOSSLESS.iter();
            known.any(|lossless| lossless.eq_ignore_ascii_case(extension))
        })
    };
    let paths = input.paths("source");
    paths.is_empty() || !paths.iter().all(is_lossless)
}

fn options(input: &Input) -> Options {
    let side = |id| {
        u32::try_from(input.number(id))
            .ok()
            .filter(|side| *side > 0)
    };
    let (width, height) = (side("width"), side("height"));
    let wish = Wish {
        width,
        height,
        fit: if width.is_some() && height.is_some() {
            Fit::from_choice(input.choice("fit"))
        } else {
            Fit::Inside
        },
    };
    let quality = if has_quality(input) {
        input.number("quality")
    } else {
        QUALITY
    };
    Options {
        target: Target::from_choice(input.choice("to")),
        quality: u8::try_from(quality.clamp(1, 100)).unwrap_or(100),
        wish,
        removes_metadata: input.is_on("removes_metadata"),
    }
}

/// Reads a complete file.
fn read(path: &Path) -> Result<Vec<u8>, Problem> {
    let content = Content::File(path).bytes(picture::FILE_LIMIT)?;
    Ok(content.into_owned())
}

/// Describes files if all of them are images.
fn describe_files(paths: &[PathBuf]) -> Option<String> {
    if paths.len() > FILES_LIMIT {
        return None;
    }
    let [path] = paths else {
        let are_images = paths.iter().all(|path| start_of(path).is_some());
        return are_images.then(|| format::count(paths.len(), "image"));
    };
    let (mut file, start) = start_of(path)?;
    let name = picture::format_name(&start)?;
    let size = picture::known_format(&start).and_then(|format| {
        file.seek(SeekFrom::Start(0)).ok()?;
        let reader = ImageReader::with_format(BufReader::new(file), format);
        reader.into_dimensions().ok()
    });
    Some(match size {
        Some((width, height)) => {
            format!("{name} image, {}", picture::dimensions(width, height))
        }
        None => format!("{name} image"),
    })
}

/// Returns the open file and its first bytes if the file is an image. The result is `None`
/// for a file whose content is not on this Mac.
fn start_of(path: &Path) -> Option<(File, Vec<u8>)> {
    start_with(path, kogu_files::is_cloud_only)
}

/// Returns the start of a file. The parameter `is_cloud_only` lets a test replace the flag
/// that only macOS can set.
fn start_with(path: &Path, is_cloud_only: fn(&Metadata) -> bool) -> Option<(File, Vec<u8>)> {
    let metadata = fs::metadata(path).ok()?;
    // The app would wait for the other end of a pipe, or macOS would download the content.
    if !metadata.is_file() || is_cloud_only(&metadata) {
        return None;
    }
    let mut file = File::open(path).ok()?;
    let mut start = Vec::new();
    file.by_ref()
        .take(START_BYTES)
        .read_to_end(&mut start)
        .ok()?;
    picture::format_name(&start)?;
    Some((file, start))
}
