//! The Kogu user interface.
#![allow(
    missing_docs,
    missing_debug_implementations,
    reason = "the library exists only for the app and its tests"
)]

pub mod actions;
pub mod catalog;
pub mod quit;
pub mod runner;
pub mod settings;
pub mod ui;
pub mod work;

use std::path::PathBuf;

use futures_channel::mpsc;
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, AsyncApp, Entity, Pixels, QuitMode, Result, Size,
    TaskExt as _, TitlebarOptions, Window, WindowBounds, WindowOptions, component::TitleBar, point,
    px, size,
};
use kogu_macos::{Shared, WindowFrame};
use kogu_tool::{Clipping, Tool};
use kogu_ui::{assets::Assets, theme};

use crate::{
    catalog::Catalog,
    quit::QuitQuestion,
    settings::Settings,
    ui::{Shell, page::trash::Trash},
};

const WINDOW_SIZE: Size<Pixels> = size(px(1_200.), px(780.));
const MIN_WINDOW_SIZE: Size<Pixels> = size(px(600.), px(440.));
/// The distance of the window buttons from the corner. The buttons are in the middle of
/// the title bar.
const WINDOW_BUTTONS: (f32, f32) = (16., 17.);

/// Returns all tools in the order of the sidebar.
pub fn tools() -> Vec<Box<dyn Tool>> {
    let mut tools: Vec<Box<dyn Tool>> = [
        kogu_data::tools(),
        kogu_table::tools(),
        kogu_encode::tools(),
        kogu_text::tools(),
        kogu_security::tools(),
        kogu_keys::tools(),
        kogu_numbers::tools(),
        kogu_network::tools(),
        kogu_reference::tools(),
        kogu_files::tools(),
        kogu_images::tools(),
    ]
    .into_iter()
    .flatten()
    .collect();
    // The sort is stable, so the order inside a group stays.
    tools.sort_by_key(|tool| tool.info().group);
    tools
}

/// Runs the app until the user closes its window.
///
/// A second start shows the window of the first one.
pub fn run() {
    if kogu_macos::show_earlier_instance() {
        return;
    }
    hide_panic_messages();
    let (sender, values) = mpsc::unbounded();
    let app = gpui_kit::application()
        .with_assets(Assets)
        .with_quit_mode(QuitMode::Explicit);
    // The Finder and the Dock send files, also at the start of the app.
    app.on_open_urls({
        let sender = sender.clone();
        move |urls| {
            let files: Vec<PathBuf> = urls
                .iter()
                .filter_map(|url| kogu_macos::file_from_url(url))
                .collect();
            if !files.is_empty() {
                // The receiver exists until the window closes.
                let _ = sender.unbounded_send(Clipping::Paths(files));
            }
        }
    });
    let question = QuitQuestion::default();
    question.install();
    app.run(move |cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        Settings::load(cx);
        actions::init(cx);
        cx.set_global(Trash::of_macos());
        // The call can come during an update of the app, so the channel delays it.
        kogu_macos::provide_services(move |shared| {
            let _ = sender.unbounded_send(match shared {
                Shared::Text(text) => Clipping::text(text),
                Shared::Files(files) => Clipping::Paths(files),
            });
        });
        let window = gpui_kit::open_window(window_options(cx), cx, |window, cx| {
            cx.new(|cx| Shell::new(Catalog::new(tools()), window, cx))
        });
        cx.spawn(async move |cx| {
            let (window, shell) = window.await?;
            cx.update(|cx| question.follow(window, &shell, cx));
            show(window, &shell, cx)?;
            receive(values, window, &shell, cx).await
        })
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}

/// Logs only the place of a panic. Its message can contain a part of a secret input.
fn hide_panic_messages() {
    std::panic::set_hook(Box::new(|info| match info.location() {
        Some(place) => log::error!("a panic at {place}"),
        None => log::error!("a panic at an unknown place"),
    }));
}

/// Shows the window at its previous position, and saves all later positions.
fn show(window: AnyWindowHandle, shell: &Entity<Shell>, cx: &mut AsyncApp) -> Result<()> {
    let frame = window.update(cx, |_, window, _| WindowFrame::new(window))?;
    if let Some(frame) = frame {
        let minimum = (
            f64::from(MIN_WINDOW_SIZE.width),
            f64::from(MIN_WINDOW_SIZE.height),
        );
        frame.restore(minimum);
        frame.show();
    }
    window.update(cx, |_, window, cx| {
        shell.update(cx, |_, cx| {
            cx.observe_window_bounds(window, |_, window, _| save_frame(window))
                .detach();
        });
    })
}

/// A window in full-screen mode has no position, so the last frame stays saved.
fn save_frame(window: &Window) {
    if !window.is_fullscreen()
        && let Some(frame) = WindowFrame::new(window)
    {
        frame.save();
    }
}

/// Shows the files and the texts from other apps.
async fn receive(
    mut values: mpsc::UnboundedReceiver<Clipping>,
    window: AnyWindowHandle,
    shell: &Entity<Shell>,
    cx: &mut AsyncApp,
) -> Result<()> {
    while let Ok(value) = values.recv().await {
        window.update(cx, |_, window, cx| {
            shell.update(cx, |shell, cx| shell.receive(value, window, cx));
            window.activate_window();
        })?;
    }
    Ok(())
}

fn window_options(cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, WINDOW_SIZE, cx)),
        // The window appears after it has the position of the previous start.
        show: false,
        window_min_size: Some(MIN_WINDOW_SIZE),
        titlebar: Some(TitlebarOptions {
            title: Some("Kogu".into()),
            traffic_light_position: Some(point(px(WINDOW_BUTTONS.0), px(WINDOW_BUTTONS.1))),
            ..TitleBar::title_bar_options()
        }),
        ..TitleBar::window_options()
    }
}

#[cfg(test)]
mod tests {
    use kogu_ui::assets::IconName;

    use super::*;

    #[test]
    fn every_tool_has_a_visible_icon_and_its_own_identifier() {
        let mut ids = std::collections::BTreeSet::new();
        for tool in tools() {
            let info = tool.info();
            assert!(
                IconName::find(info.icon).is_some(),
                "{}: {}",
                info.id,
                info.icon
            );
            assert!(
                ids.insert(info.id),
                "two tools have the identifier {}",
                info.id
            );
        }
    }
}
