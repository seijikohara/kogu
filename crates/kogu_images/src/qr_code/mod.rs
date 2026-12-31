//! The tool for QR codes.

mod content;
mod draw;
mod explain;
mod read;
#[cfg(test)]
mod tests;

use std::borrow::Cow;

use encoding_rs::{SHIFT_JIS, WINDOWS_1252};
use kogu_tool::{
    Choice, Clip, Confidence, Content, Control, Download, Fact, Field, Group, Info, Input,
    Language, Picture, Problem, Recognition, Report, Text, Tone, Tool, Wants, format,
};
use qrcode::EcLevel;

use self::{
    draw::{Code, Look},
    explain::Meaning,
    read::{Found, Search},
};
use crate::picture;

const CREATE: &str = "create";
const READ: &str = "read";
const MODES: &[Choice] = &[Choice::new(CREATE, "Create"), Choice::new(READ, "Read")];
const CONTENTS: &[Choice] = &[
    Choice::new("text", "Text or URL"),
    Choice::new("wifi", "Wi-Fi"),
    Choice::new("contact", "Contact"),
    Choice::new("email", "E-mail"),
    Choice::new("phone", "Phone"),
];
/// The identifiers are the values in the text of a network.
const SECURITIES: &[Choice] = &[
    Choice::new("WPA", "WPA, WPA2, WPA3"),
    Choice::new("WEP", "WEP"),
    Choice::new("nopass", "None"),
];
const CORRECTIONS: &[Choice] = &[
    Choice::new("L", "L (7%)"),
    Choice::new("M", "M (15%)"),
    Choice::new("Q", "Q (25%)"),
    Choice::new("H", "H (30%)"),
];
/// The border that ISO/IEC 18004 requires, in modules.
const STANDARD_MARGIN: u32 = 4;
/// The sides of an image, in pixels.
const SIZES: (i64, i64) = (32, 4_096);
/// The largest border, in modules.
const MARGIN_LIMIT: i64 = 40;
/// A camera needs more pixels per module than a program.
const SMALL_MODULE: u32 = 3;
/// WCAG 2 requires the contrast for a readable text.
const LOW_CONTRAST: f64 = 4.5;
/// The largest picture that the start page decodes, in pixels.
const QUICK_PIXELS: u64 = 30_000_000;

static INFO: Info = Info {
    id: "qr-code",
    name: "QR Code",
    summary: "Create and read QR codes",
    group: Group::Files,
    keywords: &["qr", "barcode", "wi-fi", "wifi", "vcard", "contact", "scan"],
    icon: "qr-code",
    contacts: None,
};

/// Creates and reads QR codes.
pub struct QrCode;

impl Tool for QrCode {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn modes(&self) -> &'static [Choice] {
        MODES
    }

    fn fields(&self, input: &Input) -> Vec<Field> {
        if input.mode() == READ {
            return vec![Field::paths("source", "Image", Wants::File).or_picture()];
        }
        let mut fields = vec![
            Field::choice("content", "Content", CONTENTS),
            Field::choice("correction", "Correction", CORRECTIONS)
                .preselect("M")
                .help("The part of the code that can be damaged."),
            Field::number("size", "Size", 512, SIZES.0, SIZES.1).help("In pixels."),
            Field::number(
                "margin",
                "Border",
                i64::from(STANDARD_MARGIN),
                0,
                MARGIN_LIMIT,
            )
            .help("In modules."),
        ];
        fields.extend(content_fields(input));
        let foreground = Field::line("foreground", "Foreground").prefill("#000000");
        let background = Field::line("background", "Background").prefill("#FFFFFF");
        fields.extend([foreground, background]);
        fields
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        if input.mode() == READ {
            read(input, control)
        } else {
            create(input)
        }
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Picture(content) = clip else {
            return None;
        };
        let (width, height) = picture::size(content)?;
        if u64::from(width) * u64::from(height) > QUICK_PIXELS {
            return None;
        }
        let image = picture::load("", content).ok()?.upright();
        let search = Search::quick(image);
        let description = match search.codes.as_slice() {
            [] => return None,
            [code] => format!("QR code, {}", Meaning::of(&decode(&code.content).0).kind),
            codes => format::count(codes.len(), "QR code"),
        };
        let input = Input::new(READ).with("source", content.clone());
        Some(Recognition::new(Confidence::Likely, description, input))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        let input = Input::new(mode);
        (mode == CREATE).then(|| input.with("source", "https://example.com/menu?table=12"))
    }
}

fn content_fields(input: &Input) -> Vec<Field> {
    let phone = Field::line("phone", "Phone number").hint("+1 555 0100");
    let email = Field::line("email", "E-mail address").hint("name@example.com");
    match input.choice("content") {
        "wifi" => {
            let mut fields = vec![
                Field::choice("security", "Security", SECURITIES),
                Field::switch("is_hidden", "Hidden network", false),
                Field::line("network", "Network name"),
            ];
            if input.choice("security") != "nopass" {
                fields.push(Field::secret("password", "Password"));
            }
            fields
        }
        "contact" => vec![
            Field::line("first_name", "First name"),
            Field::line("last_name", "Last name").optional(),
            Field::line("organization", "Organization").optional(),
            phone.optional(),
            email.optional(),
            Field::line("website", "Website")
                .hint("https://example.com")
                .optional(),
        ],
        "email" => vec![
            email,
            Field::line("subject", "Subject").optional(),
            Field::text("message", "Message", Language::Plain).optional(),
        ],
        "phone" => vec![phone],
        _ => vec![Field::text("source", "Text or URL", Language::Plain)],
    }
}

fn create(input: &Input) -> Result<Report, Problem> {
    let payload = content::create(input)?;
    let look = Look {
        size: u32::try_from(input.number("size")).unwrap_or(512),
        margin: u32::try_from(input.number("margin")).unwrap_or(STANDARD_MARGIN),
        foreground: draw::parse_color(input.text("foreground"), "foreground")?,
        background: draw::parse_color(input.text("background"), "background")?,
    };
    let (level, recovery) = match input.choice("correction") {
        "L" => (EcLevel::L, "L"),
        "Q" => (EcLevel::Q, "Q"),
        "H" => (EcLevel::H, "H"),
        _ => (EcLevel::M, "M"),
    };
    let code = Code::new(&payload.text, level)?;
    let too_large = || Problem::new("Kogu cannot draw the QR code.").hint("Enter a smaller size.");
    let png = code.png(look).ok_or_else(too_large)?;

    let mut report = Report::new();
    for text in cautions(&code, look) {
        report = report.note(Tone::Caution, text);
    }
    for text in payload.cautions {
        report = report.note(Tone::Caution, text);
    }
    let size = code.image_size(look);
    let png: std::sync::Arc<[u8]> = png.into();
    report.push(Picture {
        title: "QR code".to_owned(),
        content: png.clone(),
        file_name: "qr-code.png".to_owned(),
    });
    let side = code.side;
    let used = code.used_bits as f64 / code.capacity_bits.max(1) as f64;
    report = report.facts(
        "Details",
        vec![
            Fact::new("Version", code.version.to_string()).note(format!("{side} × {side} modules")),
            Fact::new("Used capacity", format!("{:.0}%", used * 100.)).note(format!(
                "{} of {}",
                format::number(code.used_bits as u64),
                format::count(code.capacity_bits, "bit")
            )),
            Fact::new("Correction", recovery),
            Fact::new(
                "Module",
                format::count(code.module_size(look) as usize, "pixel"),
            ),
        ],
    );
    report.push(Download {
        file_name: "qr-code.png".to_owned(),
        content: png,
        detail: format!("PNG, {}", picture::dimensions(size, size)),
    });
    report.push(Download {
        file_name: "qr-code.svg".to_owned(),
        content: code.svg(look).into_bytes().into(),
        detail: "SVG, for each size".to_owned(),
    });
    // The user knows the text of the first choice.
    if input.choice("content") != "text" {
        let text = Text::new("Content", payload.text, Language::Plain, "qr-code");
        report.push(if payload.is_secret {
            text.secret()
        } else {
            text
        });
    }
    Ok(report)
}

/// Returns the reasons why a camera can fail.
fn cautions(code: &Code, look: Look) -> Vec<String> {
    let mut cautions = Vec::new();
    let contrast = draw::contrast(look.foreground, look.background);
    if contrast < LOW_CONTRAST {
        cautions.push(format!(
            "The contrast of the colors is only {contrast:.1} to 1. Some cameras cannot read the \
             code."
        ));
    } else if draw::luminance(look.foreground) > draw::luminance(look.background) {
        let text = "The code is lighter than its background. Some cameras cannot read the code.";
        cautions.push(text.to_owned());
    }
    if look.margin < STANDARD_MARGIN {
        cautions.push(format!(
            "The standard requires a border of {STANDARD_MARGIN} modules. Some cameras need it."
        ));
    }
    let size = code.image_size(look);
    if size > look.size {
        cautions.push(format!(
            "The image has {size} pixels per side, because each module needs a pixel."
        ));
    } else if code.module_size(look) < SMALL_MODULE {
        let pixels = format::count(code.module_size(look) as usize, "pixel");
        cautions.push(format!(
            "Each module has only {pixels}. Increase the size for a printed code."
        ));
    }
    cautions
}

fn read(input: &Input, control: &Control) -> Result<Report, Problem> {
    let (name, content) = if let Some(content) = input.picture("source") {
        picture::check_length(content.len())?;
        (picture::UNNAMED.to_owned(), Cow::Borrowed(&content[..]))
    } else if let Some(path) = input.paths("source").first() {
        let content = Content::File(path).bytes(picture::FILE_LIMIT)?;
        (format::file_name(path), content)
    } else {
        return Err(Problem::new("The tool needs an image.").in_field("source"));
    };
    let image = picture::load(&name, &content)?.upright();
    control.check()?;
    let search = Search::run(image, control)?;
    if search.codes.is_empty() {
        let message = if search.has_unreadable {
            format!("{name} contains a QR code that is not readable.")
        } else {
            format!("{name} contains no QR code.")
        };
        let hint = "Use a sharp image that shows the complete code with its border.";
        return Err(Problem::new(message).hint(hint));
    }
    let mut report = Report::new();
    let amount = search.codes.len();
    if amount > 1 {
        report = report.note(
            Tone::Plain,
            format!("The image contains {amount} QR codes."),
        );
    }
    for (index, code) in search.codes.iter().enumerate() {
        let number = (amount > 1).then_some(index + 1);
        report = describe(report, code, number);
    }
    Ok(report)
}

fn describe(mut report: Report, code: &Found, number: Option<usize>) -> Report {
    let title = |title: &str| match number {
        Some(number) => format!("{title} {number}"),
        None => title.to_owned(),
    };
    let (text, encoding) = decode(&code.content);
    let meaning = Meaning::of(&text);
    let content = Text::new(title("Content"), text, Language::Plain, "qr-code");
    report.push(if meaning.is_secret {
        content.secret()
    } else {
        content
    });
    let mut facts = vec![Fact::new("Type", meaning.kind)];
    facts.extend(meaning.facts);
    if let Some(encoding) = encoding {
        let fact = Fact::new("Encoding", encoding).tone(Tone::Caution);
        facts.push(fact.note("The code does not name its encoding."));
    }
    facts.push(Fact::new("Version", code.version.to_string()));
    facts.push(Fact::new("Correction", code.level));
    report.facts(title("Details"), facts)
}

/// Returns the text of a code. The second value is the name of a guessed encoding.
fn decode(content: &[u8]) -> (String, Option<&'static str>) {
    if let Ok(text) = std::str::from_utf8(content) {
        return (text.to_owned(), None);
    }
    // The letters of Japanese codes are in Shift_JIS.
    let (text, has_errors) = SHIFT_JIS.decode_without_bom_handling(content);
    if !has_errors {
        return (text.into_owned(), Some("Shift_JIS"));
    }
    let (text, _) = WINDOWS_1252.decode_without_bom_handling(content);
    (text.into_owned(), Some("Windows-1252"))
}
