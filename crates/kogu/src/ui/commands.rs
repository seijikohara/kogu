//! The commands with their names, for the palette and for the list of the keys.

use gpui_kit::{Action, App};
use kogu_tool::Trigger;
use kogu_ui::assets::IconName;

use super::Page;
use crate::actions::{
    About, ClearForm, CloseWindow, CopyResult, FillFromClipboard, Find, FindNext, FindPrevious,
    FindTool, FocusSidebar, GoTo, LargerText, LoadExample, MatchSystem, NextMode, OpenWebsite,
    PreviousMode, Quit, RedoBytes, ResetTextSize, RunTool, Save, SaveAs, ShowKeys, ShowSettings,
    ShowStart, SmallerText, StopTool, ToggleFavorite, ToggleSidebar, ToggleWrap, UndoBytes,
    UseDark, UseLight,
};

/// A part of the list of the keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Values,
    Tool,
    /// The editor for the bytes of a file.
    Hex,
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
    /// A table or a text in the result, or a file in the hex editor.
    Find,
    /// A tool that runs now.
    Run,
    /// A file in the hex editor.
    Bytes,
    /// Changed bytes that are not on the disk.
    Change,
    /// A change of the bytes that the user can take back.
    Undo,
    /// A change that the user took back.
    Redo,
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
            Need::Find => page.hex(cx).is_some() || page.can_find(cx),
            Need::Run => is_session || page.is_slow(cx),
            Need::Bytes | Need::Change | Need::Undo | Need::Redo => {
                let hex = page.hex(cx).map(|hex| hex.read(cx));
                hex.is_some_and(|hex| match self.need {
                    Need::Change => hex.is_changed(),
                    Need::Undo => hex.can_undo(),
                    Need::Redo => hex.can_redo(),
                    _ => true,
                })
            }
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
    Tool: "Find…", ["search", "filter", "rows", "text", "bytes"], Search, Find, Find;
    Tool: "Load example", ["sample"], Sparkles, LoadExample, Example;
    Tool: "Clear", ["remove", "reset"], X, ClearForm, Tool;
    Tool: "Next mode", [], ArrowDown, NextMode, Modes;
    Tool: "Previous mode", [], ArrowUp, PreviousMode, Modes;
    Tool: "Add or remove favorite", ["star"], Star, ToggleFavorite, Tool;
    Hex: "Save", ["write", "file"], Save, Save, Change;
    Hex: "Save as…", ["write", "file"], Download, SaveAs, Bytes;
    Hex: "Undo", ["back"], Undo2, UndoBytes, Undo;
    Hex: "Redo", ["repeat"], Redo2, RedoBytes, Redo;
    Hex: "Find next", ["search"], ArrowDown, FindNext, Bytes;
    Hex: "Find previous", ["search"], ArrowUp, FindPrevious, Bytes;
    Hex: "Go to…", ["position", "offset"], MapPin, GoTo, Bytes;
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
