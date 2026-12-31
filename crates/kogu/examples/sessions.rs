//! Renders the page of a connection and the hex editor, and saves the images.
//!
//! The example uses the headless renderer of GPUI, so it needs no permission to record
//! the screen. The connection is an invented tool, and the bytes are in a temporary file.
//!
//! ```sh
//! cargo run --package kogu --example sessions -- /tmp/images
//! ```
//!
//! A name after the folder renders only the scenes whose names contain it.

#[path = "sessions/tools.rs"]
#[expect(dead_code, reason = "The window tests use the rest of the module.")]
mod tools;

use std::{fs, path::Path, sync::Arc, time::Duration};

use anyhow::{Context as _, Result, ensure};
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Entity, HeadlessAppContext, Pixels, Size, Window,
    base::Root, px, size, test::TestWindowExt as _,
};
use image::{DynamicImage, RgbaImage};
use kogu::{
    actions,
    catalog::Catalog,
    settings::{Appearance, Settings, Values},
    ui::Shell,
};
use kogu_files::hex::HexEditor;
use kogu_tool::{Input, Pair, Tool};
use kogu_ui::{assets::Assets, theme};
use tempfile::TempDir;

use tools::{Chat, Remote};

const WIDE: Size<Pixels> = size(px(1_200.), px(780.));
const NARROW: Size<Pixels> = size(px(600.), px(780.));
/// The default text size of the settings, in pixels.
const TEXT: u8 = 16;
/// The text size for 137%.
const LARGE_TEXT: u8 = 22;
/// Longer than every delay of the window.
const DELAY: Duration = Duration::from_secs(1);
/// More events than the list can show at once.
const MANY: usize = 60;

/// Changes the window before the picture.
type Act = fn(&mut Scene<'_>) -> Result<()>;

/// A window with an invented connection and the hex editor.
struct Scene<'a> {
    cx: &'a mut HeadlessAppContext,
    window: AnyWindowHandle,
    shell: Entity<Shell>,
    remote: Remote,
    folder: TempDir,
}

impl Scene<'_> {
    fn load(&mut self, tool: &str, input: Input) -> Result<()> {
        let shell = self.shell.clone();
        self.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                shell.open_tool(tool, Some(input), window, cx);
            });
        })
    }

    /// Starts the connection.
    fn connect(&mut self, url: &str) -> Result<()> {
        let input = Input::new("text")
            .with("url", url)
            .with("token", "secret")
            .with("headers", vec![Pair::new("X-Room", "blue")]);
        self.load("chat", input)?;
        self.press("cmd-enter")
    }

    /// Sends events from the other side of the connection.
    fn events(&mut self, count: usize) -> Result<()> {
        for index in 1..=count {
            let text = format!("{{\"number\": {index}, \"room\": \"blue\"}}");
            self.remote.message(&text);
        }
        self.update(|_, _| {})
    }

    /// Opens a file in the hex editor.
    fn edit(&mut self, bytes: &[u8]) -> Result<()> {
        let path = self.folder.path().join("data.bin");
        fs::write(&path, bytes)?;
        self.load("hex", Input::new("").with("source", vec![path]))
    }

    /// Types a text at the focus.
    fn write(&mut self, text: &str) -> Result<()> {
        self.update(|window, cx| window.input(text, cx))
    }

    /// Presses keys, such as `cmd-f`.
    fn press(&mut self, keys: &str) -> Result<()> {
        for key in keys.split_whitespace() {
            self.update(|window, cx| window.press(key, cx))?;
        }
        Ok(())
    }

    fn click(&mut self, id: &'static str) -> Result<()> {
        self.update(|window, cx| window.click(id, cx))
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

/// Bytes with texts, numbers, and signs that have no character.
fn sample() -> Vec<u8> {
    let text = b"Kogu keeps the bytes of a file in the memory until a save.\n".iter();
    let numbers = 0..=u8::MAX;
    text.copied().chain(numbers).cycle().take(4_000).collect()
}

const SCENES: &[(&str, Act)] = &[
    ("session-new", |scene| {
        scene.load("chat", Input::new("text"))
    }),
    ("session-active", |scene| {
        scene.connect("chat://example.com/room")?;
        scene.events(6)?;
        scene.write("Hello!")?;
        scene.press("cmd-enter")?;
        scene.write("The next message")
    }),
    ("session-many", |scene| {
        scene.connect("chat://example.com/room")?;
        scene.events(MANY)?;
        scene.click("events")?;
        scene.press("home")?;
        scene.events(12)
    }),
    ("session-send-failed", |scene| {
        scene.connect("chat://example.com/room")?;
        scene.write("fail")?;
        scene.press("cmd-enter")
    }),
    ("session-failed", |scene| scene.connect("closed")),
    ("hex-new", |scene| scene.load("hex", Input::new(""))),
    ("hex-changed", |scene| {
        scene.edit(&sample())?;
        scene.press("down right right")?;
        scene.write("4b4f4755")?;
        scene.press("down tab")?;
        scene.write("new text")?;
        scene.press("cmd-f")?;
        scene.write("until")?;
        scene.press("enter")
    }),
    ("hex-selection", |scene| {
        scene.edit(&sample())?;
        scene.press("down down down shift-down shift-right shift-right")
    }),
    ("hex-digit", |scene| {
        scene.edit(&sample())?;
        scene.press("down right right right")?;
        scene.write("4")?;
        scene.press("cmd-l")?;
        scene.write("99999")?;
        scene.press("enter")
    }),
    ("hex-outdated", |scene| {
        scene.edit(&sample())?;
        scene.write("4b4f")?;
        fs::write(scene.folder.path().join("data.bin"), "other")?;
        scene.press("cmd-s")
    }),
];

/// The size of the window, the size of the text, and the appearance of each picture.
const LOOKS: &[(&str, Size<Pixels>, u8, Appearance)] = &[
    ("light", WIDE, TEXT, Appearance::Light),
    ("dark", WIDE, TEXT, Appearance::Dark),
    ("large", WIDE, LARGE_TEXT, Appearance::Light),
    ("narrow", NARROW, TEXT, Appearance::Light),
];

fn main() -> Result<()> {
    let mut arguments = std::env::args().skip(1);
    let folder = arguments.next().context("Pass the folder for the images")?;
    let names: Vec<String> = arguments.collect();
    let mut count = 0;
    for (scene, act) in SCENES {
        for (look, size, text_size, appearance) in LOOKS {
            let name = format!("{scene}-{look}");
            if !names.is_empty() && !names.iter().any(|part| name.contains(part.as_str())) {
                continue;
            }
            let values = Values {
                appearance: *appearance,
                text_size: *text_size,
                ..Values::default()
            };
            let image =
                render(values, *size, *act).with_context(|| format!("Failed to render {name}"))?;
            let path = Path::new(&folder).join(format!("{name}.png"));
            // The window is opaque, so the image needs no transparency.
            DynamicImage::from(DynamicImage::from(image).into_rgb8()).save(&path)?;
            println!("{}", path.display());
            count += 1;
        }
    }
    ensure!(count > 0, "No scene has this name");
    Ok(())
}

/// Opens the window, performs the steps, and returns the image.
fn render(values: Values, size: Size<Pixels>, act: Act) -> Result<RgbaImage> {
    let text_system = gpui_kit::platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(text_system, Arc::new(Assets), || {
        gpui_kit::platform::current_headless_renderer()
    });
    cx.allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        Settings::temporary(values, cx);
        actions::init(cx);
        cx.set_reduce_motion(true);
    });
    let remote = Remote::default();
    let tools: Vec<Box<dyn Tool>> = vec![Box::new(Chat(remote.clone())), Box::new(HexEditor)];
    let mut shell = None;
    let window = cx.open_window(size, |window, cx| {
        let view = cx.new(|cx| Shell::new(Catalog::new(tools), window, cx));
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
        remote,
        folder: TempDir::new()?,
    };
    act(&mut scene)?;
    // A part of the layout needs the size from the previous drawing.
    for _ in 0..3 {
        scene.update(|_, _| {})?;
    }
    cx.capture_screenshot(window.into())
}
