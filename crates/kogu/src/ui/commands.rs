//! The commands with their names, for the palette and for the list of the keys.

use gpui_kit::{Action, App};
use kogu_tool::Trigger;
use kogu_ui::assets::IconName;

use super::Page;
use crate::actions::{
    About, ClearForm, CloseWindow, CopyResult, FillFromClipboard, FindTool, FocusSidebar,
    LargerText, LoadExample, MatchSystem, NextMode, OpenWebsite, PreviousMode, Quit, ResetTextSize,
    RunTool, ShowKeys, ShowSettings, ShowStart, SmallerText, StopTool, ToggleFavorite,
    ToggleSidebar, ToggleWrap, UseDark, UseLight,
};

/// A part of the list of the keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Values,
    Tool,
    Window,
}

/// What a command needs. The palette hides a command that has no effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Need {
    Nothing,
    Tool,
    /// A tool with an example for its mode.
    Example,
    /// A tool with more than one mode.
    Modes,
    /// A text in the result.
    Text,
    /// A tool that runs now.
    Run,
}

/// A command that the palette can run.
pub struct Command {
    pub section: Section,
    pub label: &'static str,
    /// Other lowercase words that find the command.
    pub keywords: &'static [&'static str],
    pub icon: IconName,
    /// Creates the action.
    pub action: fn() -> Box<dyn Action>,
    need: Need,
}

impl Command {
    /// Returns whether the command has an effect. `page` is the tool in the window.
    pub fn is_possible(&self, page: Option<&Page>, cx: &App) -> bool {
        let Some(page) = page else {
            return self.need == Need::Nothing;
        };
        let is_session = matches!(page.trigger(), Trigger::Session { .. });
        match self.need {
            Need::Nothing | Need::Tool => true,
            Need::Example => page.has_example(),
            Need::Modes => page.tool().modes().len() > 1,
            Need::Text => {
                let report = page.report().read(cx).report();
                is_session || report.is_some_and(|report| !report.first_text().is_empty())
            }
            Need::Run => is_session || page.is_slow(cx),
        }
    }
}

/// Defines the commands of a section.
macro_rules! commands {
    ($($section:ident: $label:literal, $keywords:expr, $icon:ident, $action:ident, $need:ident;)+) => {
        &[$(Command {
            section: Section::$section,
            label: $label,
            keywords: &$keywords,
            icon: IconName::$icon,
            action: || Box::new($action),
            need: Need::$need,
        }),+]
    };
}

/// All commands. The palette shows them in the same order.
pub const COMMANDS: &[Command] = commands![
    Tool: "Run", ["start"], Play, RunTool, Tool;
    Tool: "Stop", ["cancel"], CircleStop, StopTool, Run;
    Tool: "Copy result", ["clipboard"], Copy, CopyResult, Text;
    Tool: "Load example", ["sample"], Sparkles, LoadExample, Example;
    Tool: "Clear", ["remove", "reset"], X, ClearForm, Tool;
    Tool: "Next mode", [], ArrowDown, NextMode, Modes;
    Tool: "Previous mode", [], ArrowUp, PreviousMode, Modes;
    Tool: "Add or remove favorite", ["star"], Star, ToggleFavorite, Tool;
    Values: "New value", ["start", "home"], House, ShowStart, Nothing;
    Values: "New value from clipboard", ["paste", "fill"], ClipboardPaste, FillFromClipboard, Nothing;
    Values: "Find a tool", ["search", "palette"], Search, FindTool, Nothing;
    Window: "Show or hide sidebar", ["list"], PanelLeft, ToggleSidebar, Nothing;
    Window: "Go to sidebar", ["list", "focus"], List, FocusSidebar, Nothing;
    Window: "Wrap or unwrap lines", ["long"], TextWrap, ToggleWrap, Nothing;
    Window: "Match macOS appearance", ["theme", "system", "color"], SunMoon, MatchSystem, Nothing;
    Window: "Light appearance", ["theme", "color"], Sun, UseLight, Nothing;
    Window: "Dark appearance", ["theme", "color"], Moon, UseDark, Nothing;
    Window: "Larger text", ["zoom", "font", "size"], AArrowUp, LargerText, Nothing;
    Window: "Smaller text", ["zoom", "font", "size"], AArrowDown, SmallerText, Nothing;
    Window: "Original text size", ["zoom", "font", "reset"], Type, ResetTextSize, Nothing;
    Window: "Settings…", ["preferences", "options"], Settings, ShowSettings, Nothing;
    Window: "Keyboard shortcuts", ["keys", "help"], Keyboard, ShowKeys, Nothing;
    Window: "About Kogu", ["version", "licenses"], Info, About, Nothing;
    Window: "Kogu on GitHub", ["website", "help"], Globe, OpenWebsite, Nothing;
    Window: "Close window", [], X, CloseWindow, Nothing;
    Window: "Quit Kogu", ["exit"], X, Quit, Nothing;
];
