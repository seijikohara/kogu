//! The information about the app.

use std::path::PathBuf;

use gpui_kit::{
    App, InteractiveElement as _, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window,
    base::TestSupportExt as _,
    component::{
        Sizable as _, StyledExt as _, WindowExt as _, button::Button, dialog::DialogEntrance,
        h_flex, v_flex,
    },
    div, img, px,
};
use kogu_ui::{
    assets::APP_ICON,
    elements::{button_caption, caption},
    theme::TITLE,
};

use super::dialog_width;
use crate::{actions::WEBSITE, ui::shell::APP_NAME};

/// The version of the app. `script/bundle` passes the version of a published build to
/// the compiler.
const VERSION: Option<&str> = option_env!("KOGU_VERSION");
/// Identifies the build. `script/bundle` passes the value to the compiler.
const BUILD: Option<&str> = option_env!("KOGU_BUILD");
/// The file that `script/bundle` adds to the app, relative to the executable.
const LIBRARY_LICENSES: &str = "../Resources/ThirdPartyLicenses.txt";

const WIDTH: f32 = 360.;
const ICON_SIZE: f32 = 80.;

/// Shows the version of the app, its website, and the licenses.
pub fn open(window: &mut Window, cx: &mut App) {
    if window.has_active_dialog(cx) {
        return;
    }
    let licenses = library_licenses();
    let focus = cx.focus_handle();
    let first = focus.clone();
    window.open_dialog(cx, move |dialog, window, cx| {
        let link = |id: &'static str, label: &'static str, url: String| {
            Button::new(id)
                .outline()
                .small()
                .label(label)
                .on_click(move |_, _, cx| cx.open_url(&url))
        };
        let version = version();
        let libraries = licenses.clone().map(|file| {
            Button::new("libraries")
                .outline()
                .small()
                .label("Libraries")
                .on_click(move |_, _, cx| cx.open_with_system(&file))
        });
        dialog
            .w(dialog_width(WIDTH, window))
            .entrance(DialogEntrance::FadeSlide)
            .on_ok(|_, _, _| false)
            .child(
                v_flex()
                    .id("about")
                    .track_focus(&focus)
                    .items_center()
                    .gap_4()
                    .child(img(APP_ICON).size(px(ICON_SIZE)))
                    .child(
                        v_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .id("name")
                                    .role(Role::Heading)
                                    .aria_label(APP_NAME)
                                    .text_size(TITLE)
                                    .font_semibold()
                                    .child(APP_NAME),
                            )
                            .child(
                                button_caption(version.clone(), cx)
                                    .id("version")
                                    .test_support()
                                    .role(Role::Label)
                                    .aria_label(version),
                            )
                            .child(caption("Free software under the MIT License", cx)),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .child(link("website", "Website", WEBSITE.to_owned()))
                            .child(link(
                                "license",
                                "License",
                                format!("{WEBSITE}/blob/main/LICENSE"),
                            ))
                            .children(libraries),
                    ),
            )
    });
    // The library would focus the first button. A held Return, which opened the dialog, would
    // then press the button.
    first.focus(window, cx);
}

fn version() -> SharedString {
    // The workflow passes an empty text without a value.
    let given = |value: Option<&'static str>| value.filter(|value| !value.is_empty());
    let version = given(VERSION).unwrap_or(env!("CARGO_PKG_VERSION"));
    match given(BUILD) {
        Some(build) => format!("Version {version} ({build})").into(),
        None => format!("Version {version}").into(),
    }
}

/// Returns the file with the licenses of the libraries. An executable outside a bundle
/// has no such file.
fn library_licenses() -> Option<PathBuf> {
    let executable = std::env::current_exe().ok()?;
    let file = executable.parent()?.join(LIBRARY_LICENSES);
    file.is_file().then_some(file)
}
