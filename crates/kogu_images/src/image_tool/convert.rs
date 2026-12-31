//! The conversion of one image.

use std::sync::Arc;

use image::{DynamicImage, ImageFormat, metadata::Orientation};
use kogu_tool::{Control, Problem, Tone, format};

use super::{
    camera::Camera,
    motion,
    resize::Wish,
    target::Target,
    write::{self, Failure, Job},
};
use crate::{
    color,
    picture::{self, PIXELS_LIMIT, dimensions},
    png_file::{self, Extras},
};

/// The longest side of a preview for a format that the window does not draw.
const PREVIEW_SIDE: u32 = 2_048;

/// What the user wants.
#[derive(Clone, Copy)]
pub struct Options {
    /// The new format. `None` keeps the format of the file.
    pub target: Option<Target>,
    /// From 1 to 100.
    pub quality: u8,
    pub wish: Wish,
    pub removes_metadata: bool,
}

/// What happened to the Exif data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Metadata {
    /// The file had none.
    Missing,
    Removed,
    Kept,
}

/// A new file, and what the tool knows about the original.
pub struct Converted {
    pub content: Arc<[u8]>,
    pub target: Target,
    /// A PNG if the window does not draw the format.
    pub preview: Option<Vec<u8>>,
    pub size: (u32, u32),
    /// The size of the original as the user sees it.
    pub old_size: (u32, u32),
    pub old_format: String,
    /// The type of the colors in the original, such as `RGB, 8 bits`.
    pub old_color: String,
    pub orientation: Orientation,
    /// The name of the ICC profile, and whether the new file contains it.
    pub profile: Option<(String, bool)>,
    pub camera: Option<Camera>,
    pub metadata: Metadata,
    /// The number of images in the animation of the new file.
    pub frames: usize,
    pub notes: Vec<(Tone, String)>,
}

/// Converts a file.
///
/// # Errors
///
/// Returns a problem if the file is no image, if the new image is too large, or if the
/// user canceled the tool.
pub fn convert(
    name: &str,
    content: &[u8],
    options: &Options,
    control: &Control,
) -> Result<Converted, Problem> {
    let loaded = picture::load(name, content)?;
    control.check()?;
    let mut notes = Vec::new();
    let kept = Target::from_source(loaded.known, &loaded.format);
    let mut image = loaded.image;
    let old_color = color_text(&image);
    image = write::without_empty_alpha(image);
    let target = options.target.or(kept).unwrap_or_else(|| {
        let target = if image.color().has_alpha() {
            Target::Png
        } else {
            Target::Jpeg
        };
        let (old, new) = (&loaded.format, target.name());
        let text = format!("Kogu does not write {old} files. The new image is a {new}.");
        notes.push((Tone::Caution, text));
        target
    });

    image.apply_orientation(loaded.orientation);
    let old_size = (image.width(), image.height());
    let size = options.wish.size(old_size.0, old_size.1);
    check_target(size, target, options.wish != Wish::default())?;
    if size.0 > old_size.0 || size.1 > old_size.1 {
        let text = "The new image is larger than the original. It contains no more details.";
        notes.push((Tone::Caution, text.to_owned()));
    }

    let camera = Camera::read(content);
    let exif = camera.as_ref().filter(|_| !options.removes_metadata);
    let exif = exif.and_then(|camera| {
        // The Exif data of a TIFF is the complete file with its pixels.
        let is_separate = loaded.known != Some(ImageFormat::Tiff) && target.keeps_metadata();
        let data = is_separate.then(|| camera.for_upright_file()).flatten();
        if data.is_none() {
            let text = "The new file cannot contain the information of the camera.";
            notes.push((Tone::Caution, text.to_owned()));
        }
        data
    });

    let count = kogu_macos::image_count(content);
    let mut moving = None;
    if count > 1 && loaded.known != Some(ImageFormat::Ico) {
        if target.can_move() {
            let read = motion::read(
                content,
                loaded.known,
                loaded.orientation,
                PIXELS_LIMIT,
                control,
            );
            moving = read?;
        }
        if moving.is_none() {
            let images = format::count(count, "image");
            let text =
                format!("The original has {images}. The new file contains only the first one.");
            notes.push((Tone::Caution, text));
        }
    }

    let profile = loaded.profile.as_deref();
    let profile_name = profile.map(|profile| color::name(profile).unwrap_or("Unknown".to_owned()));
    let is_gray = profile.and_then(color::space) == Some(b"GRAY");
    // Some encoders write no gray, and the profile must match the channels.
    let loses_gray = target == Target::WebP || image.color().has_alpha() && target != Target::Png;
    let keeps_profile = target.keeps_profile() && !(is_gray && loses_gray);
    let new_profile = profile.filter(|_| keeps_profile);
    let with_standard_colors = |image: DynamicImage| match profile {
        Some(profile) if !keeps_profile => color::to_srgb(&image, profile).unwrap_or(image),
        _ => image,
    };

    let has_alpha = image.color().has_alpha();
    let fails = |failure| failure_problem(name, target, failure);
    let mut frames = 1;
    let file = if let Some(mut motion) = moving {
        let wish = options.wish;
        for (image, _) in &mut motion.frames {
            control.check()?;
            let resized = wish.apply(std::mem::take(image));
            *image = with_standard_colors(resized.map_err(|error| fails(error.into()))?);
        }
        frames = motion.frames.len();
        if target == Target::Gif {
            motion::write_gif(&motion, control)
        } else {
            let metadata = write::webp_metadata(new_profile, exif.as_deref());
            motion::write_webp(motion, options.quality, metadata)
        }
    } else {
        let resized = options
            .wish
            .apply(image)
            .map_err(|error| fails(error.into()))?;
        control.check()?;
        let mut image = with_standard_colors(resized);
        if target == Target::Jpeg && has_alpha {
            image = picture::on_white(image);
            let text = "A JPEG has no transparency. The background of the new image is white.";
            notes.push((Tone::Caution, text.to_owned()));
        }
        let job = Job {
            image,
            profile: new_profile,
            exif: exif.as_deref(),
            quality: options.quality,
            has_one_size: options.wish != Wish::default(),
        };
        write::write(job, target, control)
    };
    let file = file.map_err(fails)?;
    control.check()?;
    if target == Target::Gif && loaded.known != Some(ImageFormat::Gif) {
        notes.push((Tone::Plain, "A GIF has 256 colors or fewer.".to_owned()));
    }
    Ok(Converted {
        preview: preview(target, &file),
        content: file.into(),
        target,
        size,
        old_size,
        old_format: loaded.format,
        old_color,
        orientation: loaded.orientation,
        profile: profile_name.map(|name| (name, keeps_profile)),
        metadata: match (&camera, &exif) {
            (None, _) => Metadata::Missing,
            (_, None) => Metadata::Removed,
            _ => Metadata::Kept,
        },
        camera,
        frames,
        notes,
    })
}

/// Returns a problem if the format cannot contain an image of the size.
fn check_target(size: (u32, u32), target: Target, has_wish: bool) -> Result<(), Problem> {
    let (width, height) = size;
    picture::check_size("The new image", width, height)?;
    let limit = target.greatest_side();
    // An icon without a wish contains the usual sizes.
    let has_usual_sizes = target == Target::Ico && !has_wish;
    if width.max(height) <= limit || has_usual_sizes {
        return Ok(());
    }
    let (name, limit) = (target.name(), format::number(u64::from(limit)));
    let size = dimensions(width, height);
    let message =
        format!("The new image has {size} pixels. {name} allows {limit} pixels per side.");
    Err(Problem::new(message).hint("Enter a smaller width or height, or select another format."))
}

fn failure_problem(name: &str, target: Target, failure: Failure) -> Problem {
    match failure {
        Failure::Problem(problem) => problem,
        Failure::Encoder => Problem::new(format!("Kogu cannot write {name} as {}.", target.name()))
            .hint("Select another format."),
    }
}

/// Returns a PNG for the formats that the window does not draw.
fn preview(target: Target, file: &[u8]) -> Option<Vec<u8>> {
    if !matches!(target, Target::Avif | Target::Ico) {
        return None;
    }
    let image = picture::load("", file).ok()?.image;
    let side = image.width().max(image.height()).min(PREVIEW_SIDE);
    let wish = Wish {
        width: Some(side),
        height: Some(side),
        ..Wish::default()
    };
    png_file::write(&wish.apply(image).ok()?, Extras::default()).ok()
}

fn color_text(image: &DynamicImage) -> String {
    let color = image.color();
    let name = match (color.has_color(), color.has_alpha()) {
        (true, true) => "RGB with transparency",
        (true, false) => "RGB",
        (false, true) => "Gray with transparency",
        (false, false) => "Gray",
    };
    let bits = color.bits_per_pixel() / u16::from(color.channel_count());
    format!("{name}, {bits} bits")
}
