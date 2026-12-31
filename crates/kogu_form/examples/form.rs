//! Renders the fields of an invented tool, and saves the images.
//!
//! The example uses the headless renderer of GPUI, so it opens no window. The images
//! contain no data of this Mac.
//!
//! ```sh
//! cargo run --package kogu_form --example form -- /tmp/images
//! ```

use std::{path::Path, sync::Arc, time::Duration};

use anyhow::{Context as _, Result};
use gpui_kit::{
    AppContext as _, Context, Entity, HeadlessAppContext, IntoElement, ParentElement as _, Pixels,
    Render, Size, Styled as _, Window, WindowAppearance,
    base::Root,
    component::{ActiveTheme as _, Theme, v_flex},
    div, px, size,
    test::TestWindowExt as _,
};
use kogu_form::{Arrangement, Form, Inputs, Options};
use kogu_tool::{Choice, Field, Input, Language, Pair, Problem, Value, Wants};
use kogu_ui::{assets::Assets, theme};

/// The time after which the lists are open.
const DELAY: Duration = Duration::from_secs(1);
/// The text sizes for 100 % and for 137 %.
const TEXT_SIZES: [(&str, Pixels); 2] = [("100", px(16.)), ("137", px(22.))];

const SCENES: [(&str, Arrangement, Size<Pixels>); 3] = [
    ("column", Arrangement::Column, size(px(900.), px(1_250.))),
    ("row", Arrangement::Row, size(px(1_280.), px(900.))),
    ("narrow", Arrangement::Column, size(px(600.), px(1_250.))),
];

const FORMATS: &[Choice] = &[
    Choice::new("json", "JSON"),
    Choice::new("yaml", "YAML"),
    Choice::new("toml", "TOML"),
];
const HASHES: &[Choice] = &[
    Choice::new("md5", "MD5"),
    Choice::new("sha1", "SHA-1"),
    Choice::new("sha256", "SHA-256"),
    Choice::new("sha384", "SHA-384"),
    Choice::new("sha512", "SHA-512"),
    Choice::new("sha3-256", "SHA3-256"),
    Choice::new("sha3-512", "SHA3-512"),
    Choice::new("blake3", "BLAKE3"),
];

const SOURCE: &str = "{\n  \"name\": \"Paper lantern\",\n  \"price\": 21.5,\n  \"stock\": ,\n  \
                      \"tags\": [\"paper\", \"light\"]\n}\n";

fn fields() -> Vec<Field> {
    vec![
        Field::choice("format", "Format", FORMATS),
        Field::choice("hash", "Algorithm", HASHES).preselect("sha256"),
        Field::switch("sorted", "Sort keys", true),
        Field::number("indent", "Indentation", 2, 0, 10),
        Field::line("url", "URL").hint("https://example.com"),
        Field::line("zone", "Time zone")
            .suggest(&["Asia/Seoul", "Asia/Tokyo", "Europe/Paris"])
            .help("The name in the IANA database"),
        Field::secret("key", "Key"),
        Field::pairs("headers", "Headers", &["Accept"], &["text/plain"]),
        Field::text("source", "Source", Language::Json),
        Field::content("content", "Content", Language::Plain),
        Field::paths("files", "Files", Wants::Files),
        Field::paths("folder", "Folder", Wants::Folder),
    ]
}

fn input(folder: &Path) -> Input {
    let headers = vec![
        Pair::new("Accept", "application/json"),
        Pair {
            is_on: false,
            ..Pair::new("Cache-Control", "no-cache")
        },
    ];
    let files = ["lantern.json", "towel.json"].map(|name| folder.join(name));
    Input::default()
        .with("zone", "Asia/Tokyo")
        .with("key", "invented")
        .with("source", SOURCE)
        .with("content", vec![folder.join("orders.csv")])
        .with("files", files.to_vec())
        .with("headers", Value::Pairs(headers))
}

struct Page {
    options: Entity<Options>,
    inputs: Entity<Inputs>,
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .size_full()
            .bg(cx.theme().background)
            .child(self.options.clone())
            .child(div().flex_1().min_h_0().child(self.inputs.clone()))
    }
}

fn main() -> Result<()> {
    let target = std::env::args()
        .nth(1)
        .context("Pass a folder for the images")?;
    let disk = tempfile::tempdir()?;
    for (name, length) in [
        ("lantern.json", 840),
        ("towel.json", 1_730),
        ("orders.csv", 52_400),
    ] {
        std::fs::write(disk.path().join(name), vec![b' '; length])?;
    }
    for (scene, arrangement, window) in SCENES {
        for (appearance, name) in [
            (WindowAppearance::Light, "light"),
            (WindowAppearance::Dark, "dark"),
        ] {
            for (percent, text) in TEXT_SIZES {
                let name = format!("{scene}-{name}-{percent}.png");
                let path = Path::new(&target).join(name);
                render(
                    &input(disk.path()),
                    arrangement,
                    window,
                    appearance,
                    text,
                    &path,
                )?;
            }
        }
    }
    Ok(())
}

fn render(
    input: &Input,
    arrangement: Arrangement,
    window: Size<Pixels>,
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
    let mut form = None;
    let window = cx.open_window(window, |window, cx| {
        let fields = form.insert(cx.new(|cx| Form::new(window, cx))).clone();
        fields.update(cx, |form, cx| {
            form.show(self::fields(), input.clone(), window, cx)
        });
        let options = cx.new(|cx| Options::new(fields.clone(), cx));
        let inputs = cx.new(|cx| Inputs::new(fields, cx));
        inputs.update(cx, |inputs, cx| inputs.set_arrangement(arrangement, cx));
        let page = cx.new(|_| Page { options, inputs });
        cx.new(|cx| Root::new(page, window, cx))
    })?;
    let form = form.context("The window has a form")?;
    cx.run_until_parked();
    // GPUI announces the appearance of a new window, which selects the theme.
    cx.update(|cx| {
        theme::apply(appearance, cx);
        Theme::update(cx, |theme| theme.font_size = text);
    });
    let comma = SOURCE.find(" ,").context("The text has a wrong comma")? + 1;
    let problem = Problem::new("A value is missing before the comma.")
        .hint("Add a value, or remove the name.")
        .in_field("source")
        .at(comma..comma + 1);
    // A part of the layout needs the size from the previous drawing.
    for step in 0..4 {
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            if step == 0 {
                form.update(cx, |form, cx| {
                    form.show_problem(Some(&problem), window, cx);
                    form.go_to("source", None, window, cx);
                });
            }
        })?;
        cx.run_until_parked();
        cx.advance_clock(DELAY);
    }
    let image = cx.capture_screenshot(window.into())?;
    image
        .save(path)
        .with_context(|| format!("Failed to save {}", path.display()))
}
