//! Renders the window with invented tools and saves the images.
//!
//! The example uses the headless renderer of GPUI, so it needs no permission to record
//! the screen. The images contain no data of this Mac.
//!
//! ```sh
//! cargo run --package kogu --example shell -- /tmp/images
//! ```
//!
//! A name after the folder renders only the scenes whose names contain it.

#[path = "shell/tools.rs"]
mod tools;

use std::{fs::File, io::BufWriter, path::Path, sync::Arc, time::Duration};

use anyhow::{Context as _, Result, ensure};
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, HeadlessAppContext, Pixels, Size,
    Window, base::Root, px, size, test::TestWindowExt as _,
};
use image::{DynamicImage, RgbaImage, codecs::png::PngEncoder};
use kogu::{
    actions,
    catalog::Catalog,
    settings::{Appearance, Settings, Values},
    ui::{Shell, page::trash::Trash},
    work::Held,
};
use kogu_tool::{Clipping, Input, Progress, Tool};
use kogu_ui::{assets::Assets, theme};

const WIDE: Size<Pixels> = size(px(1_200.), px(780.));
const NARROW: Size<Pixels> = size(px(600.), px(780.));
/// The default text size of the settings, in pixels.
const TEXT: u8 = 16;
/// The text size for 137%.
const LARGE_TEXT: u8 = 22;
/// Longer than every delay of the window.
const DELAY: Duration = Duration::from_secs(1);

/// Changes the window before the picture.
type Act = fn(&mut Scene<'_>) -> Result<()>;

/// A window with tools.
struct Scene<'a> {
    cx: &'a mut HeadlessAppContext,
    window: AnyWindowHandle,
    shell: Entity<Shell>,
}

impl Scene<'_> {
    fn shell(
        &mut self,
        act: impl FnOnce(&mut Shell, &mut Window, &mut Context<Shell>),
    ) -> Result<()> {
        let shell = self.shell.clone();
        self.update(|window, cx| shell.update(cx, |shell, cx| act(shell, window, cx)))
    }

    /// Opens a tool, and presses the keys.
    fn open(&mut self, tool: &str, keys: &str) -> Result<()> {
        self.shell(|shell, window, cx| shell.open_tool(tool, None, window, cx))?;
        self.press(keys)
    }

    fn load(&mut self, tool: &str, input: Input) -> Result<()> {
        self.shell(|shell, window, cx| shell.open_tool(tool, Some(input), window, cx))
    }

    /// Types a text at the focus.
    fn write(&mut self, text: &str) -> Result<()> {
        self.update(|window, cx| window.input(text, cx))
    }

    fn receive(&mut self, clipping: Clipping) -> Result<()> {
        self.shell(|shell, window, cx| shell.receive(clipping, window, cx))
    }

    /// Presses keys, such as `cmd-k`.
    fn press(&mut self, keys: &str) -> Result<()> {
        for key in keys.split_whitespace() {
            self.update(|window, cx| window.press(key, cx))?;
        }
        Ok(())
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

const SCENES: &[(&str, Act)] = &[
    ("start", |_| Ok(())),
    ("start-quick", |scene| {
        for tool in ["letters", "compare", "copies", "lookup"] {
            scene.open(tool, "")?;
        }
        scene.press("cmd-d cmd-n down down")
    }),
    ("start-found", |scene| scene.write("example.com")),
    ("start-files", |scene| {
        let files = ["report.pdf", "photo.png", "notes.txt", "old.zip"];
        let files = files.map(|name| Path::new("/Users/ana/Documents").join(name));
        scene.receive(Clipping::Paths(files.to_vec()))
    }),
    ("start-unknown", |scene| {
        scene.receive(Clipping::Picture(vec![0; 24_000].into()))
    }),
    ("side", |scene| scene.open("letters", "alt-cmd-e cmd-d")),
    ("stack", |scene| scene.open("compare", "alt-cmd-e")),
    ("above", |scene| scene.open("dice", "")),
    ("introduction", |scene| scene.open("letters", "")),
    ("request", |scene| {
        scene.open("lookup", "alt-cmd-e cmd-enter")
    }),
    ("problem", |scene| {
        let input = Input::new("upper").with("source", "The first line\nStop!");
        scene.load("letters", input)
    }),
    ("running", |scene| {
        scene.open("letters", "alt-cmd-e")?;
        scene.cx.update(Held::install);
        scene.press("cmd-enter")?;
        let page = scene.cx.update(|cx| scene.shell.read(cx).page().cloned());
        let page = page.context("The window shows a tool")?;
        scene.update(|_, cx| {
            if let Some(control) = page.read(cx).runner().read(cx).control() {
                control.report(Progress {
                    done: 120,
                    total: Some(400),
                    text: "120 of 400 lines".to_owned(),
                });
            }
        })
    }),
    ("stopped", |scene| {
        scene.open("letters", "alt-cmd-e")?;
        scene.cx.update(Held::install);
        scene.press("cmd-enter cmd-.")
    }),
    ("quit", |scene| {
        scene.open("letters", "alt-cmd-e")?;
        let loss = "The file data.bin has 3 changes that are not on the disk.";
        scene.shell(|shell, _, _| shell.set_unsaved("letters", Some(loss.to_owned())))?;
        scene.press("cmd-w")
    }),
    ("palette", |scene| scene.press("cmd-k")),
    ("palette-search", |scene| {
        scene.open("letters", "alt-cmd-e cmd-k")?;
        scene.write("te")
    }),
    ("palette-value", |scene| {
        scene.press("cmd-k")?;
        scene.write("example.com")
    }),
    ("palette-use", |scene| {
        scene.open("letters", "alt-cmd-e")?;
        let value = Clipping::text("example.com");
        scene.shell(|shell, window, cx| shell.use_value(value, window, cx))
    }),
    ("real", |_| Ok(())),
    ("real-palette", |scene| {
        scene.press("cmd-k")?;
        scene.write("text")
    }),
    ("real-found", |scene| {
        scene.write(r#"{"name": "Kogu", "parts": 10, "length": 2.0}"#)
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
    let is_selected =
        |name: &str| names.is_empty() || names.iter().any(|part| name.contains(part.as_str()));
    let mut count = 0;
    for (scene, act) in SCENES {
        for (look, size, text_size, appearance) in LOOKS {
            let name = format!("{scene}-{look}");
            if !is_selected(&name) {
                continue;
            }
            let tools = if scene.starts_with("real") {
                kogu::tools()
            } else {
                tools::all()
            };
            let values = Values {
                appearance: *appearance,
                text_size: *text_size,
                ..Values::default()
            };
            let image = render(tools, values, *size, *act)
                .with_context(|| format!("Failed to render {name}"))?;
            save(Path::new(&folder), &name, image)?;
            count += 1;
        }
    }
    ensure!(count > 0, "No scene has this name");
    Ok(())
}

/// Opens the window, performs the steps, and returns the image.
fn render(
    tools: Vec<Box<dyn Tool>>,
    values: Values,
    size: Size<Pixels>,
    act: Act,
) -> Result<RgbaImage> {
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
        cx.set_global(Trash::new(|_| Err("The example has no Trash.".to_owned())));
        cx.set_reduce_motion(true);
    });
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
    image.write_with_encoder(PngEncoder::new(file))?;
    println!("{}", path.display());
    Ok(())
}
