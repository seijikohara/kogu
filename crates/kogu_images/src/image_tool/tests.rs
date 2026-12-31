use std::{io::Cursor, num::NonZeroU32, time::Duration};

use image::{DynamicImage, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
use kogu_tool::{Download, Part, Picture, Table, Tone, testing};
use tempfile::TempDir;

use super::*;
use crate::color;

const HEIC: &[u8] = include_bytes!("../../testdata/camera.heic");
const JPEG: &[u8] = include_bytes!("../../testdata/camera.jpg");

/// A folder with the files of a test.
struct Files {
    folder: TempDir,
    paths: Vec<PathBuf>,
}

impl Files {
    fn new(files: &[(&str, &[u8])]) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let paths = files.iter().map(|(name, content)| {
            let path = folder.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, content).unwrap();
            path
        });
        Self {
            paths: paths.collect(),
            folder,
        }
    }

    fn input(&self, to: &'static str) -> Input {
        Input::new("")
            .with("source", self.paths.clone())
            .with_choice("to", to)
    }
}

fn run(input: Input) -> Report {
    testing::run(&Image, input).unwrap()
}

fn written(image: &DynamicImage, format: ImageFormat) -> Vec<u8> {
    let mut file = Cursor::new(Vec::new());
    image.write_to(&mut file, format).unwrap();
    file.into_inner()
}

/// An image with a smooth change of the colors.
fn sample(width: u32, height: u32) -> DynamicImage {
    RgbImage::from_fn(width, height, |x, y| {
        let part = |position: u32, side: u32| (position * 255 / side) as u8;
        Rgb([part(x, width), part(y, height), 90])
    })
    .into()
}

fn download(report: &Report) -> &Download {
    let file = report.parts.iter().find_map(|part| match part {
        Part::Download(download) => Some(download),
        _ => None,
    });
    file.unwrap()
}

fn picture(report: &Report) -> &Picture {
    let picture = report.parts.iter().find_map(|part| match part {
        Part::Picture(picture) => Some(picture),
        _ => None,
    });
    picture.unwrap()
}

fn table(report: &Report) -> &Table {
    let table = report.parts.iter().find_map(|part| match part {
        Part::Table(table) => Some(table),
        _ => None,
    });
    table.unwrap()
}

fn cautions(report: &Report) -> Vec<&str> {
    let notes = report.parts.iter().filter_map(|part| match part {
        Part::Note(note) if note.tone == Tone::Caution => Some(note.text.as_str()),
        _ => None,
    });
    notes.collect()
}

/// Decodes a file with macOS, so the check does not depend on the crates that wrote it.
fn decoded(content: &[u8]) -> RgbaImage {
    let pixels = kogu_macos::read_image(content, picture::PIXELS_LIMIT).unwrap();
    RgbaImage::from_raw(pixels.width, pixels.height, pixels.pixels).unwrap()
}

fn is_near(left: Rgba<u8>, right: [u8; 4], distance: u8) -> bool {
    let mut pairs = left.0.iter().zip(right);
    pairs.all(|(left, right)| left.abs_diff(right) <= distance)
}

#[test]
fn writes_each_format() {
    let files = Files::new(&[("photo.png", &written(&sample(64, 48), ImageFormat::Png))]);
    for (to, name, start) in [
        ("keep", "photo.png", &b"\x89PNG"[..]),
        ("png", "photo.png", b"\x89PNG"),
        ("jpeg", "photo.jpg", b"\xff\xd8\xff"),
        ("webp", "photo.webp", b"RIFF"),
        ("avif", "photo.avif", b"\0\0\0"),
        ("tiff", "photo.tiff", b"II*\0"),
        ("gif", "photo.gif", b"GIF89a"),
        ("bmp", "photo.bmp", b"BM"),
        ("ico", "photo.ico", b"\0\0\x01\0"),
    ] {
        let report = run(files.input(to));
        let file = download(&report);
        assert_eq!(file.file_name, name);
        assert!(file.content.starts_with(start), "{to}");
        let image = decoded(&file.content);
        if to != "ico" {
            assert_eq!(image.dimensions(), (64, 48), "{to}");
            // The 256 colors of a GIF have larger steps.
            let distance = if to == "gif" { 16 } else { 8 };
            let pixel = image[(32, 24)];
            assert!(
                is_near(pixel, [127, 127, 90, 255], distance),
                "{to}: {pixel:?}"
            );
            assert_eq!(report.fact("Dimensions"), Some("64 × 48"));
        }
        // The window draws neither AVIF nor ICO.
        let shown = picture::known_format(&picture(&report).content);
        assert!(
            shown.is_some_and(|format| format != ImageFormat::Ico),
            "{to}"
        );
        assert_eq!(cautions(&report), [""; 0], "{to}");
    }
}

#[test]
fn a_photo_becomes_upright_without_its_information() {
    let files = Files::new(&[("photo.jpg", JPEG)]);
    let report = run(files.input("keep"));
    let content = &download(&report).content;
    let image = decoded(content);
    assert_eq!(image.dimensions(), (48, 64));
    assert!(is_near(image[(40, 8)], [255, 0, 0, 255], 12));
    assert!(is_near(image[(8, 8)], [0, 0, 255, 255], 12));
    assert!(camera::Camera::read(content).is_none());
    assert_eq!(
        kogu_macos::read_image(content, 10_000).unwrap().orientation,
        1
    );
    assert_eq!(report.fact("Orientation"), Some("Upright"));
    assert_eq!(report.fact("Metadata"), Some("Removed"));
    // The profile stays, because the colors would change without it.
    assert_eq!(report.fact("Color profile"), Some("Display P3"));
    let profile = picture::load("", content).unwrap().profile.unwrap();
    assert_eq!(color::name(&profile).as_deref(), Some("Display P3"));
    let note = "The original contains the location of the camera. The new file does not.";
    assert_eq!(cautions(&report), [note]);
    assert_eq!(table(&report).rows[0][1].text, "35.50000, 139.25000");
}

#[test]
fn the_information_can_stay() {
    let files = Files::new(&[("photo.jpg", JPEG)]);
    for to in ["jpeg", "png", "webp", "avif"] {
        let report = run(files.input(to).with("removes_metadata", false));
        assert_eq!(report.fact("Metadata"), Some("Kept"), "{to}");
        let content = &download(&report).content;
        let kept = camera::Camera::read(content).unwrap();
        assert_eq!(kept.location(), Some((35.5, 139.25)), "{to}");
        // The pixels are upright, so another program must not turn them again.
        let pixels = kogu_macos::read_image(content, 10_000).unwrap();
        assert_eq!((pixels.width, pixels.height), (48, 64), "{to}");
        assert_eq!(pixels.orientation, 1, "{to}");
        let note = "The new file contains the location of the camera.";
        assert_eq!(cautions(&report), [note], "{to}");
    }
    let report = run(files.input("bmp").with("removes_metadata", false));
    let note = "The new file cannot contain the information of the camera.";
    assert!(cautions(&report).contains(&note));
    assert_eq!(report.fact("Metadata"), Some("Removed"));
}

#[test]
fn a_heic_becomes_a_jpeg() {
    let files = Files::new(&[("IMG_1.HEIC", HEIC)]);
    let report = run(files.input("keep"));
    assert_eq!(download(&report).file_name, "IMG_1.jpg");
    let note = "Kogu does not write HEIC files. The new image is a JPEG.";
    assert!(cautions(&report).contains(&note));
    assert_eq!(report.fact("Dimensions"), Some("48 × 64"));
}

#[test]
fn a_format_without_a_profile_gets_standard_colors() {
    let files = Files::new(&[("photo.jpg", JPEG)]);
    for to in ["avif", "bmp", "gif"] {
        let report = run(files.input(to));
        assert_eq!(report.fact("Color profile"), Some("sRGB"), "{to}");
        let image = decoded(&download(&report).content);
        // The red of Display P3 is outside sRGB.
        assert!(is_near(image[(40, 8)], [255, 0, 0, 255], 14), "{to}");
    }
}

#[test]
fn a_lower_quality_makes_a_file_smaller() {
    let files = Files::new(&[("a.png", &written(&sample(96, 96), ImageFormat::Png))]);
    for to in ["jpeg", "webp", "avif"] {
        let size = |quality: i64| {
            let report = run(files.input(to).with("quality", quality));
            download(&report).content.len()
        };
        assert!(size(20) < size(95), "{to}");
    }
    let report = run(files.input("webp").with("quality", 100));
    assert_eq!(report.fact("Compression"), Some("Without loss"));
    let image = decoded(&download(&report).content);
    assert_eq!(
        DynamicImage::from(image).into_rgb8(),
        sample(96, 96).into_rgb8()
    );
}

#[test]
fn changes_the_size() {
    let files = Files::new(&[("a.png", &written(&sample(60, 30), ImageFormat::Png))]);
    let size = |width: i64, height: i64, fit: &'static str| {
        let input = files
            .input("png")
            .with("width", width)
            .with("height", height);
        let report = run(input.with_choice("fit", fit));
        decoded(&download(&report).content).dimensions()
    };
    assert_eq!(size(20, 0, "inside"), (20, 10));
    assert_eq!(size(0, 10, "inside"), (20, 10));
    assert_eq!(size(20, 20, "inside"), (20, 10));
    assert_eq!(size(20, 20, "fill"), (20, 20));
    assert_eq!(size(20, 20, "stretch"), (20, 20));
    let report = run(files.input("png").with("width", 90));
    let note = "The new image is larger than the original. It contains no more details.";
    assert_eq!(cautions(&report), [note]);
}

#[test]
fn a_jpeg_has_a_white_background() {
    let image = RgbaImage::from_fn(16, 16, |x, _| {
        Rgba([255, 0, 0, if x < 8 { 0 } else { 255 }])
    });
    let files = Files::new(&[("a.png", &written(&image.into(), ImageFormat::Png))]);
    let report = run(files.input("jpeg"));
    let image = decoded(&download(&report).content);
    assert!(is_near(image[(1, 8)], [255; 4], 6));
    assert!(is_near(image[(14, 8)], [255, 0, 0, 255], 6));
    let note = "A JPEG has no transparency. The background of the new image is white.";
    assert_eq!(cautions(&report), [note]);
    for to in ["webp", "avif", "png", "tiff"] {
        let image = decoded(&download(&run(files.input(to))).content);
        assert_eq!(image[(1, 8)].0[3], 0, "{to}");
        assert!(is_near(image[(14, 8)], [255, 0, 0, 255], 8), "{to}");
    }
}

#[test]
fn an_icon_contains_the_usual_sizes() {
    let files = Files::new(&[("logo.png", &written(&sample(100, 50), ImageFormat::Png))]);
    let report = run(files.input("ico"));
    assert_eq!(report.fact("Dimensions"), Some("16, 32, 48, 64 pixels"));
    let content = &download(&report).content;
    // Byte 4 contains the number of images. Each entry has 16 bytes.
    assert_eq!(content[4], 4);
    let sides: Vec<_> = (0..4).map(|index| content[6 + index * 16]).collect();
    assert_eq!(sides, [16, 32, 48, 64]);
    let largest = image::load_from_memory(content).unwrap().into_rgba8();
    assert_eq!(largest.dimensions(), (64, 64));
    assert_eq!(largest[(32, 4)].0[3], 0);
    assert_eq!(largest[(32, 32)].0[3], 255);
    let report = run(files.input("ico").with("width", 20));
    assert_eq!(report.fact("Dimensions"), Some("20 × 10"));
    let problem = testing::run(&Image, files.input("ico").with("width", 300)).unwrap_err();
    assert_eq!(
        problem.message,
        "The new image has 300 × 150 pixels. ICO allows 256 pixels per side."
    );
}

/// Three images with a moving transparent square. The animation runs twice.
fn animation() -> motion::Motion {
    let frames = (0..3).map(|index| {
        let image = RgbaImage::from_fn(30, 20, |x, _| {
            if x / 10 == index {
                Rgba([200, 0, 0, 255])
            } else {
                Rgba([0; 4])
            }
        });
        (
            image.into(),
            Duration::from_millis(100 + 50 * u64::from(index)),
        )
    });
    motion::Motion {
        frames: frames.collect(),
        plays: NonZeroU32::new(2),
    }
}

#[test]
fn an_animation_keeps_all_images() {
    let gif = motion::write_gif(&animation(), &Control::default());
    let gif = gif.unwrap_or_else(|_| panic!("the encoder failed"));
    let files = Files::new(&[("move.gif", &gif)]);
    for to in ["gif", "webp"] {
        let report = run(files.input(to).with("width", 15));
        assert_eq!(report.fact("Animation"), Some("3 images"), "{to}");
        let content = &download(&report).content;
        assert_eq!(kogu_macos::image_count(content), 3, "{to}");
        let read = motion::read(
            content,
            picture::known_format(content),
            image::metadata::Orientation::NoTransforms,
            10_000,
            &Control::default(),
        );
        let motion = read.unwrap().unwrap();
        assert_eq!(motion.plays, NonZeroU32::new(2), "{to}");
        let delays: Vec<_> = motion
            .frames
            .iter()
            .map(|(_, delay)| delay.as_millis())
            .collect();
        assert_eq!(delays, [100, 150, 200], "{to}");
        // The square of the first image does not stay in the second one.
        let second = motion.frames[1].0.to_rgba8();
        assert_eq!(second.dimensions(), (15, 10));
        // The smaller size gives the edge a trace of the next pixels.
        assert!(second[(2, 5)].0[3] <= 2, "{to}");
        assert!(is_near(second[(7, 5)], [200, 0, 0, 255], 12), "{to}");
    }
    let report = run(files.input("png"));
    let note = "The original has 3 images. The new file contains only the first one.";
    assert_eq!(cautions(&report), [note]);
    assert_eq!(report.fact("Animation"), None);
}

#[test]
fn several_images_become_an_archive() {
    let png = written(&sample(20, 20), ImageFormat::Png);
    let files = Files::new(&[
        ("one/a.png", &png),
        ("two/A.png", &png),
        ("photo.jpg", JPEG),
        ("broken.png", &png[..60]),
    ]);
    let report = run(files.input("webp"));
    let notes = report.parts.iter().filter_map(|part| match part {
        Part::Note(note) => Some((note.tone, note.text.as_str())),
        _ => None,
    });
    let notes: Vec<_> = notes.collect();
    assert_eq!(
        notes[0],
        (
            Tone::Bad,
            "Kogu did not convert 1 image. The table shows the reasons."
        )
    );
    assert_eq!(
        notes[2],
        (
            Tone::Caution,
            "1 original contains the location of the camera. The new files do not."
        )
    );
    let table = table(&report);
    assert_eq!(table.rows.len(), 4);
    assert_eq!(
        table.rows[3][5].text,
        "broken.png is damaged or not complete."
    );
    let content = Cursor::new(&download(&report).content);
    let mut archive = zip::ZipArchive::new(content).unwrap();
    let names = archive.file_names().map(|name| name.unwrap().into_owned());
    let names: Vec<_> = names.collect();
    assert_eq!(names, ["a.webp", "A 2.webp", "photo.webp"]);
    let mut content = Vec::new();
    archive
        .by_name("photo.webp")
        .unwrap()
        .read_to_end(&mut content)
        .unwrap();
    assert_eq!(decoded(&content).dimensions(), (48, 64));
}

#[test]
fn a_canceled_conversion_stops() {
    let files = Files::new(&[("a.jpg", JPEG), ("b.jpg", JPEG)]);
    let input = testing::complete(&Image, files.input("webp"));
    let control = Control::default();
    control.cancel();
    assert!(Image.run(&input, &control).unwrap_err().is_canceled());
}

#[test]
fn only_a_small_image_converts_without_a_click() {
    let files = Files::new(&[("a.jpg", JPEG), ("b.jpg", JPEG)]);
    let request = Trigger::Request { label: "Convert" };
    assert_eq!(Image.trigger(&files.input("webp")), request);
    let large = files.folder.path().join("large.png");
    File::create(&large).unwrap().set_len(2_000_000).unwrap();
    let input = |to| {
        Input::new("")
            .with("source", vec![large.clone()])
            .with_choice("to", to)
    };
    assert_eq!(Image.trigger(&input("webp")), Trigger::Live);
    assert_eq!(Image.trigger(&input("avif")), request);
    assert_eq!(Image.trigger(&Input::new("")), Trigger::Live);
}

#[test]
fn a_field_appears_only_with_an_effect() {
    let has = |input: &Input, id: &str| Image.fields(input).iter().any(|field| field.id == id);
    let files = Files::new(&[("a.PNG", b"")]);
    assert!(!has(&files.input("keep"), "quality"));
    assert!(has(&files.input("webp"), "quality"));
    assert!(!has(&files.input("tiff"), "quality"));
    assert!(has(
        &Files::new(&[("a.heic", b"")]).input("keep"),
        "quality"
    ));
    assert!(!has(&files.input("keep").with("width", 10), "fit"));
    assert!(has(
        &files.input("keep").with("width", 10).with("height", 10),
        "fit"
    ));
}

#[test]
fn recognizes_images() {
    let png = written(&sample(20, 10), ImageFormat::Png);
    let files = Files::new(&[("a", &png), ("b.heic", HEIC), ("c.txt", b"text")]);
    let paths = &files.paths;
    let describe = |paths: &[PathBuf]| Image.recognize(Clip::Paths(paths));
    let recognition = describe(&paths[..1]).unwrap();
    assert_eq!(recognition.description, "PNG image, 20 × 10");
    assert_eq!(recognition.confidence, Confidence::Likely);
    assert_eq!(recognition.input.paths("source"), &paths[..1]);
    assert_eq!(describe(&paths[1..2]).unwrap().description, "HEIC image");
    assert_eq!(describe(&paths[..2]).unwrap().description, "2 images");
    assert_eq!(describe(paths), None);
    assert_eq!(describe(&[files.folder.path().to_owned()]), None);
    let clip = Image.recognize(Clip::Picture(&png)).unwrap();
    assert_eq!(clip.description, "PNG image");
    assert_eq!(Image.recognize(Clip::Text("a.png")), None);
}
