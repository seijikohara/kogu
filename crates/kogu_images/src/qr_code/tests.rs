use std::{io::Cursor, path::PathBuf};

use image::{DynamicImage, GrayImage, ImageFormat, Luma, Rgba, RgbaImage, imageops};
use kogu_tool::{Part, testing};
use tempfile::TempDir;

use super::*;

fn text(source: &str) -> Input {
    Input::new(CREATE).with("source", source)
}

fn run(input: Input) -> Report {
    testing::run(&QrCode, input).unwrap()
}

fn picture_of(report: &Report) -> DynamicImage {
    let content = report.parts.iter().find_map(|part| match part {
        Part::Picture(picture) => Some(picture.content.clone()),
        _ => None,
    });
    image::load_from_memory(&content.unwrap()).unwrap()
}

/// Saves an image, and reads it with the tool.
fn read_back(image: &DynamicImage) -> Result<Report, Problem> {
    let folder: TempDir = tempfile::tempdir().unwrap();
    let path: PathBuf = folder.path().join("code.png");
    image.save_with_format(&path, ImageFormat::Png).unwrap();
    testing::run(&QrCode, Input::new(READ).with("source", vec![path]))
}

fn notes(report: &Report) -> Vec<&str> {
    let notes = report.parts.iter().filter_map(|part| match part {
        Part::Note(note) => Some(note.text.as_str()),
        _ => None,
    });
    notes.collect()
}

#[test]
fn reads_what_it_creates() {
    let long = "a1 値 ".repeat(120);
    for source in [
        "a",
        "0123456789",
        "HTTPS://EXAMPLE.COM/A",
        "https://example.com/a?b=c#d",
        "日本語のテキスト、カタカナ、漢字",
        "👩‍👩‍👧‍👦",
        "line 1\r\nline 2\n",
        &long,
    ] {
        for level in ["L", "M", "Q", "H"] {
            let level = CORRECTIONS
                .iter()
                .find(|choice| choice.id == level)
                .unwrap()
                .id;
            let report = run(text(source).with_choice("correction", level));
            assert_eq!(notes(&report), [""; 0], "{source} {level}");
            let read = read_back(&picture_of(&report)).unwrap();
            assert_eq!(read.first_text(), source, "{level}");
            assert_eq!(read.fact("Correction"), Some(level));
            assert_eq!(read.fact("Version"), report.fact("Version"));
        }
    }
}

#[test]
fn the_defaults_create_a_code_with_512_pixels() {
    let report = run(QrCode.example(CREATE).unwrap());
    let image = picture_of(&report);
    assert_eq!((image.width(), image.height()), (512, 512));
    assert_eq!(image.to_rgb8()[(0, 0)].0, [255; 3]);
    assert_eq!(report.fact("Correction"), Some("M"));
    let files = report.parts.iter().filter_map(|part| match part {
        Part::Download(file) => Some(file.file_name.as_str()),
        _ => None,
    });
    assert_eq!(files.collect::<Vec<_>>(), ["qr-code.png", "qr-code.svg"]);
}

#[test]
fn a_network_has_a_secret_text() {
    let input = Input::new(CREATE)
        .with_choice("content", "wifi")
        .with("network", "Café; 1")
        .with("password", "pass:word\\1")
        .with("is_hidden", true);
    let report = run(input.clone());
    let expected = r"WIFI:T:WPA;S:Café\; 1;P:pass\:word\\1;H:true;;";
    assert_eq!(report.first_text(), expected);
    let is_secret = |report: &Report| {
        let mut parts = report.parts.iter();
        parts.any(|part| matches!(part, Part::Text(text) if text.is_secret))
    };
    assert!(is_secret(&report));
    let read = read_back(&picture_of(&report)).unwrap();
    assert!(is_secret(&read));
    assert_eq!(read.fact("Network name"), Some("Café; 1"));
    assert_eq!(read.fact("Password"), Some("pass:word\\1"));
    assert!(!format!("{report:?}{read:?}").contains("pass:word"));
    let open = run(input.with_choice("security", "nopass"));
    assert_eq!(open.first_text(), r"WIFI:T:nopass;S:Café\; 1;H:true;;");
    assert!(!is_secret(&open));
}

#[test]
fn each_content_has_its_fields() {
    let fields = |content: &'static str| {
        let input = Input::new(CREATE).with_choice("content", content);
        let input = testing::complete(&QrCode, input);
        let fields = QrCode.fields(&input).into_iter();
        fields
            .filter(|field| field.is_required)
            .map(|field| field.id)
            .collect::<Vec<_>>()
    };
    let colors = ["foreground", "background"];
    assert_eq!(fields("text"), [&["source"], &colors[..]].concat());
    assert_eq!(
        fields("wifi"),
        [&["network", "password"], &colors[..]].concat()
    );
    assert_eq!(fields("contact"), [&["first_name"], &colors[..]].concat());
    assert_eq!(fields("email"), [&["email"], &colors[..]].concat());
    assert_eq!(fields("phone"), [&["phone"], &colors[..]].concat());
    let input = Input::new(CREATE)
        .with_choice("content", "phone")
        .with("phone", "+1 555 0100");
    assert_eq!(run(input).first_text(), "tel:+15550100");
}

#[test]
fn warns_about_codes_that_a_camera_cannot_read() {
    let first = |input: Input| notes(&run(input)).first().map(|note| (*note).to_owned());
    let colors = |foreground: &str, background: &str| {
        text("a")
            .with("foreground", foreground)
            .with("background", background)
    };
    let low = first(colors("#888", "#FFFFFF")).unwrap();
    assert!(
        low.starts_with("The contrast of the colors is only 3.5 to 1."),
        "{low}"
    );
    let light = first(colors("#FFFFFF", "#000000")).unwrap();
    assert!(light.starts_with("The code is lighter than its background."));
    assert_eq!(first(colors("#003366", "#FFFFFF")), None);
    let border = first(text("a").with("margin", 1)).unwrap();
    assert!(border.starts_with("The standard requires a border of 4 modules."));
    let small = first(text("a").with("size", 60)).unwrap();
    assert!(
        small.starts_with("Each module has only 2 pixels."),
        "{small}"
    );
    let tiny = first(text(&"a".repeat(200)).with("size", 32)).unwrap();
    assert!(tiny.contains("pixels per side"), "{tiny}");
}

#[test]
fn a_wrong_value_names_its_field() {
    let problem = testing::run(&QrCode, text("a").with("background", "white")).unwrap_err();
    assert_eq!(problem.message, "“white” is not a color.");
    assert_eq!(problem.field, Some("background"));
    let problem = testing::run(&QrCode, text(&"a".repeat(3000))).unwrap_err();
    assert_eq!(
        problem.message,
        "The content has 3,000 bytes. A QR code with the selected correction contains 2,331 \
         bytes or fewer."
    );
}

/// Draws a code with black modules.
fn code(source: &str, size: i64) -> GrayImage {
    picture_of(&run(text(source).with("size", size))).into_luma8()
}

#[test]
fn reads_several_codes_of_different_sizes() {
    let mut page = GrayImage::from_pixel(2400, 1600, Luma([240]));
    imageops::replace(&mut page, &code("first", 900), 60, 300);
    imageops::replace(&mut page, &code("https://example.com/2", 200), 1200, 100);
    imageops::replace(&mut page, &code("third", 400), 1700, 1000);
    let report = read_back(&page.into()).unwrap();
    assert_eq!(notes(&report), ["The image contains 3 QR codes."]);
    let texts = report.parts.iter().filter_map(|part| match part {
        Part::Text(text) => Some(text.content.as_str()),
        _ => None,
    });
    let mut texts: Vec<_> = texts.collect();
    texts.sort_unstable();
    assert_eq!(texts, ["first", "https://example.com/2", "third"]);
}

#[test]
fn reads_unusual_images() {
    // One pixel per module.
    let tiny = code("tiny", 32);
    assert_eq!(read_back(&tiny.into()).unwrap().first_text(), "tiny");
    let mut light = code("light", 300);
    imageops::invert(&mut light);
    assert_eq!(read_back(&light.into()).unwrap().first_text(), "light");
    let dark = code("clear", 300);
    let clear = RgbaImage::from_fn(300, 300, |x, y| Rgba([0, 0, 0, 255 - dark[(x, y)].0[0]]));
    assert_eq!(read_back(&clear.into()).unwrap().first_text(), "clear");
    let turned = imageops::rotate90(&code("turned", 300));
    assert_eq!(read_back(&turned.into()).unwrap().first_text(), "turned");
}

#[test]
fn an_image_without_a_code_has_a_reason() {
    let empty = read_back(&DynamicImage::new_rgb8(100, 100)).unwrap_err();
    assert_eq!(empty.message, "code.png contains no QR code.");
    // A pattern without a code must not need a long time.
    let mut seed = 1_u32;
    let noise = GrayImage::from_fn(1600, 1600, |_, _| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        Luma([(seed >> 24) as u8])
    });
    assert!(read_back(&noise.into()).is_err());
    let mut damaged = code("a longer text for a larger code", 400);
    for y in 150..260 {
        for x in 60..340 {
            damaged[(x, y)] = Luma([0]);
        }
    }
    let problem = read_back(&damaged.into()).unwrap_err();
    assert_eq!(
        problem.message,
        "code.png contains a QR code that is not readable."
    );
}

#[test]
fn guesses_an_old_encoding() {
    // python3: "日本".encode("shift_jis"), "naïve".encode("cp1252")
    assert_eq!(
        decode(b"\x93\xfa\x96\x7b"),
        ("日本".to_owned(), Some("Shift_JIS"))
    );
    assert_eq!(
        decode(b"na\xefve\xff"),
        ("naïveÿ".to_owned(), Some("Windows-1252"))
    );
    assert_eq!(decode("値".as_bytes()), ("値".to_owned(), None));
}

#[test]
fn recognizes_a_picture_with_a_code() {
    let png = |image: DynamicImage| {
        let mut file = Cursor::new(Vec::new());
        image.write_to(&mut file, ImageFormat::Png).unwrap();
        std::sync::Arc::<[u8]>::from(file.into_inner())
    };
    let network = "WIFI:T:WPA;S:home;P:hunter22;;";
    let content = png(code(network, 300).into());
    let recognition = QrCode.recognize(Clip::Picture(&content)).unwrap();
    assert_eq!(recognition.description, "QR code, Wi-Fi network");
    assert_eq!(recognition.input.mode(), READ);
    testing::check_recognition(&QrCode, &recognition);
    let report = testing::run(&QrCode, recognition.input).unwrap();
    assert_eq!(report.first_text(), network);
    let empty = png(DynamicImage::new_rgb8(50, 50));
    let input = Input::new(READ).with("source", empty.clone());
    let problem = testing::run(&QrCode, input).unwrap_err();
    assert_eq!(problem.message, "The image contains no QR code.");
    assert_eq!(QrCode.recognize(Clip::Picture(&empty)), None);
    assert_eq!(QrCode.recognize(Clip::Text("https://example.com")), None);
}

#[test]
fn a_text_of_another_tool_becomes_a_code() {
    let input = QrCode.receive(&"abc".into()).unwrap();
    assert_eq!((input.mode(), input.text("source")), (CREATE, "abc"));
}
