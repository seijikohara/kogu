//! Renders invented results, and saves the images.
//!
//! The example uses the headless renderer of GPUI, so it opens no window. The images
//! contain no data of this Mac.
//!
//! ```sh
//! cargo run --package kogu_report --example report -- /tmp/images
//! ```
//!
//! A second argument selects the scenes that contain it in their names, such as `table`.

mod structures;
mod texts;

use std::{io::Cursor, path::Path, sync::Arc, time::Duration};

use anyhow::{Context as _, Result};
use gpui_kit::{
    App, AppContext as _, Context, Entity, HeadlessAppContext, IntoElement, ParentElement as _,
    Pixels, Render, Size, Styled as _, Window, WindowAppearance,
    base::Root,
    component::{ActiveTheme as _, Theme},
    div, px, size,
    test::TestWindowExt as _,
};
use image::{Rgba, RgbaImage};
use kogu_report::ReportView;
use kogu_tool::{
    Cell, Column, Download, Fact, Language, Meter, Picture, Report, Table, Text, Tone,
};
use kogu_ui::{assets::Assets, theme};

/// The time after which all delayed changes are visible.
const DELAY: Duration = Duration::from_secs(1);
/// The text sizes for 100 % and for 137 %.
const TEXT_SIZES: [(&str, Pixels); 2] = [("100", px(16.)), ("137", px(22.))];

const WIDE: Size<Pixels> = size(px(1_100.), px(820.));
const NARROW: Size<Pixels> = size(px(600.), px(820.));

/// Creates the result of a scene.
type Scene = fn() -> Report;
/// Uses the window as a user.
type Act = fn(&mut Window, &mut App);

const SCENES: &[(&str, Scene, Size<Pixels>, Option<Act>)] = &[
    ("values", values, WIDE, None),
    ("values-narrow", values, NARROW, None),
    ("table", table, WIDE, None),
    ("table-narrow", table, NARROW, None),
    ("pictures", pictures, WIDE, None),
    ("pictures-narrow", pictures, NARROW, None),
    ("several", several, WIDE, None),
    ("several-narrow", several, NARROW, None),
    (
        "tree",
        structures::tree,
        WIDE,
        Some(structures::select_node),
    ),
    ("tree-narrow", structures::tree, NARROW, None),
    (
        "bytes",
        structures::bytes,
        WIDE,
        Some(structures::select_bytes),
    ),
    ("bytes-narrow", structures::bytes, NARROW, None),
    (
        "files",
        structures::files,
        WIDE,
        Some(structures::select_file),
    ),
    ("files-narrow", structures::files, NARROW, None),
    ("marks", texts::marks, WIDE, Some(texts::point_at_mark)),
    ("marks-narrow", texts::marks, NARROW, None),
    ("diff", texts::diff, WIDE, None),
    ("diff-changes", texts::diff, WIDE, Some(texts::show_changes)),
    (
        "diff-narrow",
        texts::diff,
        NARROW,
        Some(texts::show_changes),
    ),
    ("markdown", texts::markdown, WIDE, None),
    ("markdown-narrow", texts::markdown, NARROW, None),
];

const PAYLOAD: &str = "{\n  \"sub\": \"lantern-21\",\n  \"name\": \"Paper lantern\",\n  \
                       \"admin\": false,\n  \"exp\": 1767225600\n}\n";

/// Short parts above the only large part, which fills the window.
fn values() -> Report {
    Report::new()
        .note(Tone::Good, "The signature matches the key.")
        .note(Tone::Caution, "The token expires in 12 minutes.")
        .note(Tone::Bad, "The issuer is not the expected one.")
        .facts(
            "Token",
            vec![
                Fact::new("Algorithm", "HS256"),
                Fact::new("Key", "an invented key").secret(),
                Fact::new("Expires", "2026-01-01 09:00:00")
                    .tone(Tone::Caution)
                    .note("in 12 minutes"),
                Fact::new(
                    "Fingerprint",
                    "3f:a1:09:7c:55:e0:12:bb:90:41:6d:28:fe:73:c4:1a:0b:9e:d2:67",
                ),
            ],
        )
        .with(Meter {
            title: "Strength".to_owned(),
            share: 0.72,
            value: "92 bits".to_owned(),
            tone: Tone::Good,
        })
        .with(Text::new("Payload", PAYLOAD, Language::Json, "payload"))
}

fn files(count: u32) -> Table {
    const NAMES: [&str; 5] = [
        "lantern",
        "towel",
        "a very long name for a cup",
        "bowl",
        "tray",
    ];
    let row = |index: u32| {
        let bytes = f64::from(index * 7_919 % 90_000);
        let state = match index % 7 {
            3 => Cell::from("Modified").tone(Tone::Caution),
            5 => Cell::from("Missing").tone(Tone::Bad),
            _ => Cell::from("Unchanged"),
        };
        vec![
            Cell::from(format!(
                "{}-{index}.json",
                NAMES[index as usize % NAMES.len()]
            )),
            Cell::ordered(format!("{:.1} KB", bytes / 1_000.), bytes),
            state,
            Cell::from("The checksum in the list belongs to the file in the folder of the shop."),
        ]
    };
    Table {
        title: "Files".to_owned(),
        columns: vec![
            Column::code("Name"),
            Column::number("Size"),
            Column::new("State"),
            Column::new("Explanation"),
        ],
        rows: (0..count).map(row).collect(),
    }
}

fn table() -> Report {
    Report::new()
        .note(Tone::Bad, "14 of 100 files are missing.")
        .with(files(100))
}

fn png(width: u32, height: u32, pixel: impl Fn(u32, u32) -> Rgba<u8>) -> Arc<[u8]> {
    let mut file = Cursor::new(Vec::new());
    RgbaImage::from_fn(width, height, pixel)
        .write_to(&mut file, image::ImageFormat::Png)
        .expect("the memory accepts all bytes");
    file.into_inner().into()
}

fn pictures() -> Report {
    // The pattern is similar to a QR code, but contains no data.
    let code = png(29, 29, |x, y| {
        let is_dark = (x * 7 + y * 13 + x * y) % 5 < 2;
        Rgba(if is_dark { [0, 0, 0, 255] } else { [255; 4] })
    });
    let circle = png(1_600, 500, |x, y| {
        let (x, y) = (f64::from(x) / 800. - 1., f64::from(y) / 250. - 1.);
        let is_inside = x * x + y * y < 0.9;
        Rgba([217, 119, 6, if is_inside { 220 } else { 0 }])
    });
    let picture = |title: &str, content, file_name: &str| Picture {
        title: title.to_owned(),
        content,
        file_name: file_name.to_owned(),
    };
    Report::new()
        .with(picture("QR code", code, "code.png"))
        .with(picture("Banner", circle, "banner.png"))
        .with(picture("Damaged", Arc::from(*b"no picture"), "damaged.png"))
        .with(Download {
            file_name: "lantern.tar.gz".to_owned(),
            content: Arc::from([0; 48_200]),
            detail: "12 files".to_owned(),
        })
}

/// Several large parts, which have the height of their content.
fn several() -> Report {
    let lines = (1..=80).map(|line| format!("line {line} of an invented file\n"));
    Report::new()
        .with(
            Text::new(
                "Password",
                "an invented password",
                Language::Plain,
                "password",
            )
            .secret(),
        )
        .with(files(4))
        .with(Table {
            title: "Problems".to_owned(),
            columns: vec![Column::number("Line"), Column::new("Problem")],
            rows: Vec::new(),
        })
        .with(Text::new(
            "Output",
            lines.collect::<String>(),
            Language::Plain,
            "output",
        ))
}

struct Page(Entity<ReportView>);

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(cx.theme().background)
            .child(self.0.clone())
    }
}

fn main() -> Result<()> {
    let target = std::env::args()
        .nth(1)
        .context("Pass a folder for the images")?;
    let filter = std::env::args().nth(2).unwrap_or_default();
    for (scene, report, window, act) in SCENES {
        if !scene.contains(&filter) {
            continue;
        }
        for (appearance, name) in [
            (WindowAppearance::Light, "light"),
            (WindowAppearance::Dark, "dark"),
        ] {
            for (percent, text) in TEXT_SIZES {
                let path = Path::new(&target).join(format!("{scene}-{name}-{percent}.png"));
                render(report(), *window, *act, appearance, text, &path)?;
            }
        }
    }
    Ok(())
}

fn render(
    report: Report,
    window: Size<Pixels>,
    act: Option<Act>,
    appearance: WindowAppearance,
    text: Pixels,
    path: &Path,
) -> Result<()> {
    let text_system = gpui_kit::platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(text_system, Arc::new(Assets), || {
        gpui_kit::platform::current_headless_renderer()
    });
    cx.allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        cx.set_reduce_motion(true);
    });
    let window = cx.open_window(window, |window, cx| {
        let view = cx.new(|cx| ReportView::new(window, cx));
        view.update(cx, |view, cx| view.show(Arc::new(report), window, cx));
        let page = cx.new(|_| Page(view));
        cx.new(|cx| Root::new(page, window, cx))
    })?;
    cx.run_until_parked();
    // GPUI announces the appearance of a new window, which selects the theme.
    cx.update(|cx| {
        theme::apply(appearance, cx);
        Theme::update(cx, |theme| theme.font_size = text);
    });
    // A part of the layout needs the size from the previous drawing.
    let mut draw = |act: Option<Act>| {
        for step in 0..4 {
            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                if let Some(act) = act.filter(|_| step == 0) {
                    act(window, cx);
                }
            })?;
            cx.run_until_parked();
            cx.advance_clock(DELAY);
        }
        anyhow::Ok(())
    };
    draw(None)?;
    if act.is_some() {
        draw(act)?;
    }
    let image = cx.capture_screenshot(window.into())?;
    image
        .save(path)
        .with_context(|| format!("Failed to save {}", path.display()))
}
