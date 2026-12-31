//! The settings of the app.
//!
//! macOS keeps the settings in the user defaults. The app reads them at the start, and
//! writes them after every change. The settings never contain the input or the result of a
//! tool.

use gpui_kit::{App, Global, Pixels, WindowAppearance, component::Theme, px};
use kogu_ui::theme;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::catalog::Catalog;

/// The key in the user defaults.
pub const KEY: &str = "settings";
/// The text sizes in pixels, from the smallest to the largest.
pub const TEXT_SIZES: [u8; 9] = [12, 13, 14, 15, 16, 17, 18, 20, 22];
/// The number of tools in the list of recent tools.
pub const RECENT_LIMIT: usize = 8;
const DEFAULT_TEXT_SIZE: u8 = 16;

/// The colors of the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Appearance {
    /// The window follows macOS.
    #[default]
    System,
    Light,
    Dark,
}

/// The values that a user can change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Values {
    pub appearance: Appearance,
    /// The size of the text in pixels.
    pub text_size: u8,
    /// Whether the window hides the list of the tools.
    pub hides_sidebar: bool,
    /// Whether a text continues a long line in the next row.
    pub wraps_lines: bool,
    /// The identifiers of the favorite tools, in the order in which the user added them.
    pub favorites: Vec<String>,
    /// The identifiers of the last tools. The latest one is the first one.
    pub recent: Vec<String>,
}

impl Default for Values {
    fn default() -> Self {
        Self {
            appearance: Appearance::default(),
            text_size: DEFAULT_TEXT_SIZE,
            hides_sidebar: false,
            wraps_lines: true,
            favorites: Vec::new(),
            recent: Vec::new(),
        }
    }
}

impl Values {
    /// Reads every value on its own. A damaged value, or a value of another version of the
    /// app, gets its default, and all other values stay.
    fn read(text: &str) -> Self {
        let saved: Map<String, Value> = serde_json::from_str(text)
            .inspect_err(|error| log::warn!("the settings are not valid: {error}"))
            .unwrap_or_default();
        let mut values = Self::default();
        for (name, value) in saved {
            let Ok(Value::Object(mut fields)) = serde_json::to_value(&values) else {
                break;
            };
            fields.insert(name.clone(), value);
            match serde_json::from_value(Value::Object(fields)) {
                Ok(changed) => values = changed,
                Err(error) => log::warn!("the setting {name} is not valid: {error}"),
            }
        }
        // A damaged size must not make the window unusable.
        values.text_size = values
            .text_size
            .clamp(TEXT_SIZES[0], TEXT_SIZES[TEXT_SIZES.len() - 1]);
        values.recent.truncate(RECENT_LIMIT);
        values
    }

    /// Removes the tools that do not exist any more.
    pub fn keep_tools(&mut self, catalog: &Catalog) {
        for ids in [&mut self.favorites, &mut self.recent] {
            ids.retain(|id| catalog.find(id).is_some());
        }
    }

    /// Selects the next larger or smaller text.
    pub fn change_text_size(&mut self, is_larger: bool) {
        let larger = TEXT_SIZES.iter().find(|size| **size > self.text_size);
        let smaller = TEXT_SIZES.iter().rfind(|size| **size < self.text_size);
        if let Some(size) = if is_larger { larger } else { smaller } {
            self.text_size = *size;
        }
    }

    /// Selects the text size of a new installation.
    pub fn reset_text_size(&mut self) {
        self.text_size = DEFAULT_TEXT_SIZE;
    }

    pub fn is_favorite(&self, id: &str) -> bool {
        self.favorites.iter().any(|favorite| favorite == id)
    }

    /// Adds a tool to the end of the favorites, or removes it.
    pub fn toggle_favorite(&mut self, id: &str) {
        if self.is_favorite(id) {
            self.favorites.retain(|favorite| favorite != id);
        } else {
            self.favorites.push(id.to_owned());
        }
    }

    /// Moves a tool to the start of the recent tools.
    pub fn remember(&mut self, id: &str) {
        self.recent.retain(|recent| recent != id);
        self.recent.insert(0, id.to_owned());
        self.recent.truncate(RECENT_LIMIT);
    }

    fn text_size(&self) -> Pixels {
        px(f32::from(self.text_size))
    }
}

/// The current settings.
#[derive(Debug)]
pub struct Settings {
    values: Values,
    is_saved: bool,
}

impl Global for Settings {}

impl Settings {
    /// Reads the settings, and makes them available. Call the function after
    /// `kogu_ui::theme::init`.
    pub fn load(cx: &mut App) {
        let values = kogu_macos::read_text(KEY).map(|text| Values::read(&text));
        Self::install(values.unwrap_or_default(), true, cx);
    }

    /// Makes settings available that the app never saves.
    pub fn temporary(values: Values, cx: &mut App) {
        Self::install(values, false, cx);
    }

    fn install(values: Values, is_saved: bool, cx: &mut App) {
        cx.set_global(Self { values, is_saved });
        Self::apply(cx);
    }

    /// Returns the current values.
    pub fn get(cx: &App) -> &Values {
        &cx.global::<Self>().values
    }

    /// Changes the values, and saves them.
    pub fn update(cx: &mut App, change: impl FnOnce(&mut Values)) {
        let mut values = Self::get(cx).clone();
        change(&mut values);
        if values == *Self::get(cx) {
            return;
        }
        let is_saved = cx.global::<Self>().is_saved;
        if is_saved {
            match serde_json::to_string(&values) {
                Ok(text) => kogu_macos::write_text(KEY, &text),
                Err(error) => log::error!("the settings are not saved: {error}"),
            }
        }
        // The assignment informs the observers of the global.
        cx.set_global(Self { values, is_saved });
        Self::apply(cx);
    }

    /// Changes the colors and the size of the text to the settings. Call the function also
    /// after a change of the appearance of macOS.
    pub fn apply(cx: &mut App) {
        let values = Self::get(cx);
        let size = values.text_size();
        let appearance = match values.appearance {
            Appearance::System => cx.window_appearance(),
            Appearance::Light => WindowAppearance::Light,
            Appearance::Dark => WindowAppearance::Dark,
        };
        let is_dark = matches!(
            appearance,
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        );
        if Theme::global(cx).is_dark() != is_dark {
            theme::apply(appearance, cx);
        }
        if Theme::global(cx).font_size != size {
            Theme::update(cx, |theme| theme.font_size = size);
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;
    use kogu_tool::{Control, Field, Group, Info, Input, Problem, Report, Tool};

    use super::*;

    #[test]
    fn the_text_size_stays_in_its_limits() {
        let mut values = Values::default();
        for _ in 0..20 {
            values.change_text_size(true);
        }
        assert_eq!(values.text_size, 22);
        for _ in 0..20 {
            values.change_text_size(false);
        }
        assert_eq!(values.text_size, 12);
        values.reset_text_size();
        assert_eq!(values.text_size, DEFAULT_TEXT_SIZE);
        assert_eq!(Values::read(r#"{"text_size":200}"#).text_size, 22);
        assert_eq!(Values::read(r#"{"text_size":0}"#).text_size, 12);
    }

    #[test]
    fn a_damaged_or_unknown_value_gets_its_default() {
        let expected = Values {
            appearance: Appearance::Dark,
            hides_sidebar: true,
            favorites: vec!["json".into()],
            ..Values::default()
        };
        let read = Values::read(
            r#"{"text_size":"big","hides_sidebar":true,"unknown":1,"recent":[1],
                "appearance":"dark","favorites":["json"]}"#,
        );
        assert_eq!(read, expected);
        assert_eq!(Values::read(r#"{"appearance":"sepia"}"#), Values::default());
        for damaged in ["{", "[]", "", "null"] {
            assert_eq!(Values::read(damaged), Values::default(), "{damaged}");
        }
        let text = serde_json::to_string(&expected).unwrap();
        assert_eq!(Values::read(&text), expected);
    }

    #[test]
    fn the_recent_tools_are_different_and_limited() {
        let mut values = Values::default();
        for number in 0..10 {
            values.remember(&number.to_string());
        }
        values.remember("5");
        assert_eq!(values.recent, ["5", "9", "8", "7", "6", "4", "3", "2"]);
        values.toggle_favorite("a");
        values.toggle_favorite("b");
        values.toggle_favorite("a");
        assert_eq!(values.favorites, ["b"]);
    }

    struct Pretend;

    impl Tool for Pretend {
        fn info(&self) -> &'static Info {
            &Info {
                id: "here",
                name: "Here",
                summary: "Exist",
                group: Group::Data,
                keywords: &[],
                icon: "braces",
                contacts: None,
            }
        }

        fn fields(&self, _: &Input) -> Vec<Field> {
            Vec::new()
        }

        fn run(&self, _: &Input, _: &Control) -> Result<Report, Problem> {
            Ok(Report::new())
        }
    }

    #[test]
    fn a_removed_tool_disappears() {
        let mut values = Values {
            favorites: vec!["gone".into(), "here".into()],
            recent: vec!["here".into(), "gone".into()],
            ..Values::default()
        };
        values.keep_tools(&Catalog::new(vec![Box::new(Pretend)]));
        assert_eq!(values.favorites, ["here"]);
        assert_eq!(values.recent, ["here"]);
    }

    #[gpui_kit::test]
    fn a_change_applies_at_once(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            theme::init(cx);
            Settings::temporary(Values::default(), cx);
            assert!(!Theme::global(cx).is_dark());
            Settings::update(cx, |values| {
                values.appearance = Appearance::Dark;
                values.change_text_size(true);
            });
            assert!(Theme::global(cx).is_dark());
            assert_eq!(Theme::global(cx).font_size, px(17.));
        });
    }
}
