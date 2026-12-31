//! The colors and the text sizes.
//!
//! The file `theme.json` contains the colors of the components. This module adds the
//! colors that only a result needs.

use std::rc::Rc;

use gpui_kit::{
    Anchor, App, Global, Hsla, Pixels, Rems, WindowAppearance,
    component::{ActiveTheme as _, Theme, ThemeConfig, ThemeMode, ThemeSet},
    px, rems, rgb,
};
use kogu_tool::Tone;

use crate::assets::IconName;

/// The text size of titles.
pub const TITLE: Rems = rems(1.0625);
/// The text size of lists and controls.
pub const BODY: Rems = rems(0.8125);
/// The text size of secondary information.
pub const CAPTION: Rems = rems(0.71875);

/// The height of the title bar. Its controls need more space than a title.
pub const TITLE_BAR_HEIGHT: Pixels = px(48.);

const THEMES: &str = include_str!("../assets/theme.json");

/// The colors of marked parts, for example of the groups of a regular expression:
/// yellow, blue, green, rose, violet, and teal.
const LIGHT_MARKS: [u32; 6] = [0xF2B900, 0x4E8FD9, 0x3FA66A, 0xD9628F, 0x8E6BD1, 0x1F9FA0];
const DARK_MARKS: [u32; 6] = [0xF5C518, 0x7FB0F2, 0x6CCB95, 0xEE8DB3, 0xB79CEB, 0x4FC4BE];
/// The part of the color in the background of a marked text. The text stays readable.
const MARK_OPACITY: f32 = 0.3;

/// The themes of the light and the dark appearance.
struct Themes {
    light: Rc<ThemeConfig>,
    dark: Rc<ThemeConfig>,
}

impl Global for Themes {}

/// Installs the colors, and follows the appearance of macOS.
///
/// Call the function once, after `gpui_kit::init`.
pub fn init(cx: &mut App) {
    let (light, dark) = load();
    cx.set_global(Themes {
        light: Rc::new(light),
        dark: Rc::new(dark),
    });
    apply(cx.window_appearance(), cx);
}

/// Changes the colors to an appearance.
pub fn apply(appearance: WindowAppearance, cx: &mut App) {
    let themes = cx.global::<Themes>();
    let (light, dark) = (themes.light.clone(), themes.dark.clone());
    Theme::update(cx, |theme| {
        theme.light_theme = light;
        theme.dark_theme = dark;
        // The top right corner has the buttons of the page and of the first result.
        theme.notification.placement = Anchor::BottomRight;
    });
    Theme::change(appearance, None, cx);
}

fn load() -> (ThemeConfig, ThemeConfig) {
    let set: ThemeSet = serde_json::from_str(THEMES).expect("the embedded themes are valid");
    let find = |mode| {
        set.themes
            .iter()
            .find(|theme| theme.mode == mode)
            .expect("the file contains both themes")
            .clone()
    };
    (find(ThemeMode::Light), find(ThemeMode::Dark))
}

/// Returns the color of a text with a meaning.
pub fn tone_color(tone: Tone, cx: &App) -> Hsla {
    let theme = cx.theme();
    match tone {
        Tone::Plain => theme.foreground,
        Tone::Good => theme.green,
        Tone::Caution => theme.yellow,
        Tone::Bad => theme.red,
    }
}

/// Returns the icon of a meaning. A person who does not see the colors needs it.
pub fn tone_icon(tone: Tone) -> Option<IconName> {
    match tone {
        Tone::Plain => None,
        Tone::Good => Some(IconName::CircleCheck),
        Tone::Caution => Some(IconName::TriangleAlert),
        Tone::Bad => Some(IconName::CircleX),
    }
}

/// Returns the color of the folding ruler. Use it only for areas and lines without a
/// text.
pub fn ruler_color(cx: &App) -> Hsla {
    cx.theme().primary
}

/// Returns the color of a marked part, for an underline or a legend.
pub fn mark_color(number: usize, cx: &App) -> Hsla {
    let colors = if cx.theme().is_dark() {
        DARK_MARKS
    } else {
        LIGHT_MARKS
    };
    rgb(colors[number % colors.len()]).into()
}

/// Returns the background of a marked part.
pub fn mark_background(number: usize, cx: &App) -> Hsla {
    mark_color(number, cx).opacity(MARK_OPACITY)
}

#[cfg(test)]
mod tests {
    use gpui_kit::{Rgba, TestAppContext};

    use super::*;

    /// The contrast that WCAG 2.2 requires for text.
    const TEXT: f32 = 4.5;

    fn luminance(color: Hsla) -> f32 {
        let Rgba { r, g, b, .. } = color.into();
        let linear = |value: f32| {
            if value <= 0.039_28 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.212_6 * linear(r) + 0.715_2 * linear(g) + 0.072_2 * linear(b)
    }

    fn contrast(first: Hsla, second: Hsla) -> f32 {
        let (first, second) = (luminance(first), luminance(second));
        (first.max(second) + 0.05) / (first.min(second) + 0.05)
    }

    #[gpui_kit::test]
    fn every_color_is_readable(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            init(cx);
            for appearance in [WindowAppearance::Light, WindowAppearance::Dark] {
                apply(appearance, cx);
                let theme = cx.theme();
                assert_eq!(theme.notification.placement, Anchor::BottomRight);
                let surfaces = [
                    theme.background,
                    theme.sidebar,
                    theme.status_bar,
                    theme.list_hover,
                    theme.background.blend(theme.list_active),
                ];
                let texts = [
                    theme.muted_foreground,
                    theme.link,
                    tone_color(Tone::Plain, cx),
                    tone_color(Tone::Good, cx),
                    tone_color(Tone::Caution, cx),
                    tone_color(Tone::Bad, cx),
                ];
                for surface in surfaces {
                    for text in texts {
                        let contrast = contrast(text, surface);
                        assert!(
                            contrast >= TEXT,
                            "{appearance:?}: {text} on {surface} has {contrast:.2}"
                        );
                    }
                }
                // The component `Alert` puts these colors on a faint tint of them.
                for color in [theme.success, theme.warning, theme.danger] {
                    let surface = theme.background.blend(color.opacity(0.04));
                    assert!(contrast(color, surface) >= TEXT, "{appearance:?}: {color}");
                }
                assert!(contrast(theme.primary_foreground, theme.primary) >= TEXT);
                assert!(contrast(theme.danger_foreground, theme.danger) >= TEXT);
                for number in 0..LIGHT_MARKS.len() {
                    let surface = theme.background.blend(mark_background(number, cx));
                    assert!(contrast(theme.foreground, surface) >= TEXT);
                }
            }
        });
    }
}
