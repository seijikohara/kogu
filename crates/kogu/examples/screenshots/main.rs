//! Renders the images of the documentation.
//!
//! The example uses the headless renderer of GPUI, so it needs no permission to record
//! the screen. The images contain no data of this Mac, and do not depend on the time.
//!
//! ```sh
//! cargo run --package kogu --example screenshots -- docs/images
//! ```
//!
//! A name after the folder renders only the scenes whose names contain it.

use std::{fs::File, io::BufWriter, path::Path, sync::Arc, time::Duration};

use anyhow::{Context as _, Result, ensure};
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, HeadlessAppContext, Pixels,
    ScrollDelta, Size, Window, base::Root, point, px, size, test::TestWindowExt as _,
};
use image::{
    DynamicImage, RgbaImage,
    codecs::png::{CompressionType, FilterType, PngEncoder},
};
use kogu::{
    actions,
    catalog::Catalog,
    settings::{Appearance, Settings, Values},
    ui::{Shell, page::trash::Trash},
};
use kogu_tool::{Clipping, Input};
use kogu_ui::{assets::Assets, theme};

const WINDOW: Size<Pixels> = size(px(1_280.), px(800.));
/// The height of the sentence and of the numbers above a comparison.
const COMPARISON: Pixels = px(209.);
/// Longer than every delay of the window.
const DELAY: Duration = Duration::from_secs(1);

const LINK: &str = "https://shop.example.com:8443/search?q=red+shoes&size=42#results";
/// A token without times. The page shows the distance between a time and today, so the
/// image of the example of the tool changes every day.
const TOKEN: &str = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCIsImtpZCI6ImV4YW1wbGUtMSJ9.eyJpc3MiOiJodHRwczovL2xvZ2luLmV4YW1wbGUuY29tIiwic3ViIjoidXNlci00ODIxIiwiYXVkIjpbIm9yZGVycyIsImludm9pY2VzIl0sIm5hbWUiOiJIYW5ha28gRXhhbXBsZSIsInNjb3BlIjoicmVhZCB3cml0ZSJ9.6jVDSXzIp4SEzRMQqvizoddwwFJhheIdRzQ2HVneYLI";
/// The secret for `TOKEN`. It protects nothing.
const SECRET: &str = "an example secret for the tokens of Kogu";
/// A list in JSON, which the trail decodes.
const ENCODED_LIST: &str = "\
W3sicGxhY2UiOiJLeW90byIsInN0YXRpb25zIjozMSwib3BlbmVkIjoxOTgxfSx7InBsYWNlIjoi\
U2FwcG9ybyIsInN0YXRpb25zIjo0Niwib3BlbmVkIjoxOTcxfSx7InBsYWNlIjoiU2VuZGFpIiwi\
c3RhdGlvbnMiOjI5LCJvcGVuZWQiOjE5ODd9XQ==";
const LIST: &str = r#"[{"place":"Kyoto","stations":31,"opened":1981},{"place":"Sapporo","stations":46,"opened":1971},{"place":"Sendai","stations":29,"opened":1987}]"#;

/// Changes the window before the picture.
type Act = fn(&mut Scene<'_>) -> Result<()>;

const SCENES: &[(&str, Act)] = &[
    ("start", |scene| scene.write(LINK)),
    ("json", |scene| scene.show_example("structured-data")),
    ("compare", |scene| {
        scene.show_example("compare")?;
        let way = ScrollDelta::Pixels(point(px(0.), -COMPARISON));
        scene.update(|window, cx| window.scroll("report", way, cx))
    }),
    ("table", |scene| scene.show_example("table")),
    ("token", |scene| {
        let input = Input::new("read").with("source", TOKEN).with("key", SECRET);
        scene.shell(|shell, window, cx| shell.open_tool("jwt", Some(input), window, cx))
    }),
    ("trail", |scene| {
        scene.write(ENCODED_LIST)?;
        scene.press("enter")?;
        scene.use_value("structured data", LIST)?;
        scene.use_value("table", LIST)
    }),
];

/// A window with the tools of the app.
struct Scene<'a> {
    cx: &'a mut HeadlessAppContext,
    window: AnyWindowHandle,
    shell: Entity<Shell>,
}

impl Scene<'_> {
    fn open(&mut self, tool: &str) -> Result<()> {
        self.shell(|shell, window, cx| shell.open_tool(tool, None, window, cx))
    }

    fn show_example(&mut self, tool: &str) -> Result<()> {
        self.open(tool)?;
        self.press("alt-cmd-e")
    }

    /// Selects a tool in the list "Use in…" for a value.
    fn use_value(&mut self, tool: &str, value: &str) -> Result<()> {
        let value = Clipping::text(value);
        self.shell(|shell, window, cx| shell.use_value(value, window, cx))?;
        self.write(tool)?;
        self.press("enter")
    }

    fn shell(
        &mut self,
        act: impl FnOnce(&mut Shell, &mut Window, &mut Context<Shell>),
    ) -> Result<()> {
        let shell = self.shell.clone();
        self.update(|window, cx| shell.update(cx, |shell, cx| act(shell, window, cx)))
    }

    /// Types a text at the focus.
    fn write(&mut self, text: &str) -> Result<()> {
        self.update(|window, cx| window.input(text, cx))
    }

    /// Presses a key, such as `cmd-k`.
    fn press(&mut self, key: &str) -> Result<()> {
        self.update(|window, cx| window.press(key, cx))
    }

    fn update(&mut self, act: impl FnOnce(&mut Window, &mut App)) -> Result<()> {
        self.cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            act(window, cx);
        })?;
        self.cx.run_until_parked();
        self.cx.advance_clock(DELAY);
        self.cx.run_until_parked();
        Ok(())
    }
}

fn main() -> Result<()> {
    let mut arguments = std::env::args().skip(1);
    let folder = arguments.next().context("Pass the folder for the images")?;
    let names: Vec<String> = arguments.collect();
    let is_selected =
        |name: &str| names.is_empty() || names.iter().any(|part| name.contains(part.as_str()));
    let mut count = 0;
    for (name, act) in SCENES.iter().filter(|(name, _)| is_selected(name)) {
        for (suffix, appearance) in [("light", Appearance::Light), ("dark", Appearance::Dark)] {
            let name = format!("{name}-{suffix}");
            let image =
                render(appearance, *act).with_context(|| format!("Failed to render {name}"))?;
            save(Path::new(&folder), &name, image)?;
            count += 1;
        }
    }
    ensure!(count > 0, "No scene has this name");
    Ok(())
}

/// Opens the window, performs the steps, and returns the image.
fn render(appearance: Appearance, act: Act) -> Result<RgbaImage> {
    let text_system = gpui_kit::platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(text_system, Arc::new(Assets), || {
        gpui_kit::platform::current_headless_renderer()
    });
    // A tool can use real threads.
    cx.allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        let values = Values {
            appearance,
            ..Values::default()
        };
        Settings::temporary(values, cx);
        actions::init(cx);
        cx.set_global(Trash::new(|_| Err("The example has no Trash.".to_owned())));
        cx.set_reduce_motion(true);
    });
    let mut shell = None;
    let window = cx.open_window(WINDOW, |window, cx| {
        let view = cx.new(|cx| Shell::new(Catalog::new(kogu::tools()), window, cx));
        shell = Some(view.clone());
        cx.new(|cx| Root::new(view, window, cx))
    })?;
    cx.run_until_parked();
    // GPUI announces the appearance of a new window, which selects the theme.
    cx.update(Settings::apply);
    let mut scene = Scene {
        cx: &mut cx,
        window: window.into(),
        shell: shell.context("The window has a content")?,
    };
    act(&mut scene)?;
    // A part of the layout needs the size from the previous drawing.
    for _ in 0..3 {
        scene.update(|_, _| {})?;
    }
    cx.capture_screenshot(window.into())
}

fn save(folder: &Path, name: &str, image: RgbaImage) -> Result<()> {
    let path = folder.join(format!("{name}.png"));
    let file = BufWriter::new(File::create(&path)?);
    // The window is opaque, so the image needs no transparency.
    let image = DynamicImage::from(DynamicImage::from(image).into_rgb8());
    image.write_with_encoder(PngEncoder::new_with_quality(
        file,
        CompressionType::Best,
        FilterType::Adaptive,
    ))?;
    println!("{}", path.display());
    Ok(())
}
