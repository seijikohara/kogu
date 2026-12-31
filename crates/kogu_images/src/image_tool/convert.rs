//! The conversion of one image.

use std::{cell::Cell, sync::Arc};

use image::{DynamicImage, ImageFormat, metadata::Orientation};
use kogu_tool::{Control, Problem, Tone, format};

use super::{
    camera::Camera,
    motion,
    resize::Wish,
    target::Target,
    write::{self, Failure, Job},
    xmp::{Texts, Xmp},
};
use crate::{
    color,
    picture::{self, PIXELS_LIMIT, dimensions},
    png_file::{self, Extras},
};

/// The longest side of a preview for a format that the window does not draw.
const PREVIEW_SIDE: u32 = 2_048;
/// The pixels in all images of a new animation. All of them are in the memory at once.
const MOTION_LIMIT: u64 = PIXELS_LIMIT;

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

/// What happened to the Exif, XMP, and IPTC data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Metadata {
    /// The file had none.
    Missing,
    Removed,
    /// The new file contains one kind of the data, but not all of them.
    PartlyKept,
    Kept,
}

/// Where the location of the camera is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Location {
    Missing,
    /// Only the original contains the location.
    Removed,
    Kept,
}

/// What happened to the ICC profile. The first two values have its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Profile {
    Kept(String),
    /// The colors are sRGB now.
    Converted(String),
    /// Kogu cannot convert the colors, so they did not change.
    Unusable,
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
    pub profile: Option<Profile>,
    pub camera: Option<Camera>,
    pub metadata: Metadata,
    pub location: Location,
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
    let mut notes: Vec<_> = loaded
        .cautions
        .iter()
        .map(|text| (Tone::Caution, (*text).to_owned()))
        .collect();
    let kept = Target::from_source(loaded.known, &loaded.format);
    let mut image = loaded.image;
    let old_color = if loaded.is_cmyk {
        "CMYK".to_owned()
    } else {
        color_text(&image)
    };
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

    let changes_image = size != old_size || loaded.orientation != Orientation::NoTransforms;
    let camera = Camera::read(content);
    let texts = Texts::read(content, loaded.known);
    let exif = camera.as_ref().filter(|_| !options.removes_metadata);
    let exif = exif.and_then(|camera| {
        // The Exif data of a TIFF is the complete file with its pixels.
        let is_separate = loaded.known != Some(ImageFormat::Tiff) && target.keeps_metadata();
        let data = is_separate.then(|| camera.for_upright_file(changes_image));
        let data = data.flatten();
        if data.is_none() {
            let text = "The new file cannot contain the information of the camera.";
            notes.push((Tone::Caution, text.to_owned()));
        }
        data
    });
    let xmp = texts.xmp.as_ref();
    let xmp = xmp.filter(|_| !options.removes_metadata && target.keeps_xmp());
    let xmp = xmp.and_then(|xmp| xmp.for_upright_file(changes_image));
    if !options.removes_metadata {
        notes.extend(lost_texts(&texts, xmp.is_some()).map(|text| (Tone::Caution, text)));
    }
    // The value is true for the data that the new file contains.
    let kinds = [
        camera.is_some().then_some(exif.is_some()),
        texts.xmp.is_some().then_some(xmp.is_some()),
        texts.has_iptc.then_some(false),
    ];
    let kinds: Vec<_> = kinds.into_iter().flatten().collect();
    let metadata = match (kinds.contains(&true), kinds.contains(&false)) {
        (false, false) => Metadata::Missing,
        (false, true) => Metadata::Removed,
        (true, true) => Metadata::PartlyKept,
        (true, false) => Metadata::Kept,
    };
    let is_in_camera = camera
        .as_ref()
        .is_some_and(|camera| camera.location().is_some());
    let is_in_xmp = texts.xmp.as_ref().is_some_and(Xmp::has_location);
    let location = if is_in_camera && exif.is_some() || is_in_xmp && xmp.is_some() {
        Location::Kept
    } else if is_in_camera || is_in_xmp {
        Location::Removed
    } else {
        Location::Missing
    };

    let count = kogu_macos::image_count(content);
    let mut moving = None;
    if count > 1 && loaded.known != Some(ImageFormat::Ico) {
        if target.can_move() && motion::is_readable(loaded.known) {
            check_motion(count, size)?;
            let read = motion::read(
                content,
                loaded.known,
                loaded.orientation,
                PIXELS_LIMIT,
                control,
            );
            moving = read?;
            if let Some(motion) = &moving {
                // macOS can count the images of a damaged file in another way.
                check_motion(motion.frames.len(), size)?;
            }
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
    let is_unusable = Cell::new(false);
    let with_standard_colors = |image: DynamicImage| match profile {
        Some(profile) if !keeps_profile => color::to_srgb(&image, profile).unwrap_or_else(|| {
            is_unusable.set(true);
            image
        }),
        _ => image,
    };

    let has_alpha = image.color().has_alpha();
    let fails = |failure| failure_problem(target, failure);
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
            let metadata = write::webp_metadata(new_profile, exif.as_deref(), xmp.as_deref());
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
            xmp: xmp.as_deref(),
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
    if is_unusable.get() {
        let text = "Kogu cannot use the color profile of the original. The colors can differ.";
        notes.push((Tone::Caution, text.to_owned()));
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
        profile: profile_name.map(|name| {
            if keeps_profile {
                Profile::Kept(name)
            } else if is_unusable.get() {
                Profile::Unusable
            } else {
                Profile::Converted(name)
            }
        }),
        metadata,
        location,
        camera,
        frames,
        notes,
    })
}

/// Explains which texts of the original the new file does not contain.
fn lost_texts(texts: &Texts, keeps_xmp: bool) -> Option<String> {
    let names = match (texts.xmp.is_some() && !keeps_xmp, texts.has_iptc) {
        (false, false) => return None,
        (true, false) => "XMP",
        (false, true) => "IPTC",
        (true, true) => "XMP and IPTC",
    };
    Some(format!(
        "The new file does not contain the {names} data of the original. The data can contain \
         the author and the copyright."
    ))
}

/// Returns a problem if all images of a new animation together are too large.
fn check_motion(count: usize, (width, height): (u32, u32)) -> Result<(), Problem> {
    let pixels = u64::from(width) * u64::from(height);
    if pixels.saturating_mul(count as u64) <= MOTION_LIMIT {
        return Ok(());
    }
    Err(Problem::new(format!(
        "The new animation has {} with {} pixels. Kogu allows {} pixels in all images.",
        format::count(count, "image"),
        dimensions(width, height),
        format::number(MOTION_LIMIT)
    ))
    .hint("Enter a smaller width or height, or select a format without animations."))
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

fn failure_problem(target: Target, failure: Failure) -> Problem {
    match failure {
        Failure::Problem(problem) => problem,
        Failure::Encoder => {
            Problem::new(format!("Kogu cannot write the image as {}.", target.name()))
                .hint("Select another format.")
        }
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
