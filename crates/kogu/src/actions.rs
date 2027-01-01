//! Commands, key bindings, and menus.

use gpui_kit::{
    Action, App, ClickEvent, KeyBinding, KeyContext, Keystroke, Menu, MenuItem, OsAction,
    SharedString, SystemMenuType, Window, actions,
    component::{input, kbd::Kbd},
};
use kogu_form::INPUTS_CONTEXT;

/// The key context of the window.
pub const WINDOW_CONTEXT: &str = "Kogu";
/// The key context of a value in the place of the text on the start page.
pub const VALUE_CONTEXT: &str = "KoguValue";
/// The key context of the hex editor.
pub const HEX_CONTEXT: &str = "KoguHex";
/// The key context of the bytes in the hex editor.
pub const BYTES_CONTEXT: &str = "KoguBytes";

/// The website of the project.
pub const WEBSITE: &str = env!("CARGO_PKG_REPOSITORY");

actions!(
    kogu,
    [
        /// Shows the version of the app.
        About,
        /// Shows the settings.
        ShowSettings,
        /// Shows all keys.
        ShowKeys,
        /// Closes the app.
        Quit,
        /// Hides the window.
        Hide,
        /// Hides the windows of all other apps.
        HideOthers,
        /// Shows the windows of all apps.
        ShowAll,
        /// Opens the website of the project.
        OpenWebsite,
        /// Closes the window.
        CloseWindow,
        /// Moves the window to the Dock.
        Minimize,
        /// Resizes the window to fit the screen.
        Zoom,
        /// Finds a tool.
        FindTool,
        /// Shows the page for a value.
        ShowStart,
        /// Shows the tools for the content of the clipboard.
        FillFromClipboard,
        /// Removes the value from the start page.
        RemoveValue,
        /// Shows or hides the sidebar.
        ToggleSidebar,
        /// Moves the keyboard focus to the list of the tools.
        FocusSidebar,
        /// Continues a long line in the next row, or not.
        ToggleWrap,
        /// Uses the colors of macOS.
        MatchSystem,
        /// Uses the light colors.
        UseLight,
        /// Uses the dark colors.
        UseDark,
        /// Makes the text larger.
        LargerText,
        /// Makes the text smaller.
        SmallerText,
        /// Selects the original size of the text.
        ResetTextSize,
        /// Runs the tool.
        RunTool,
        /// Stops the tool.
        StopTool,
        /// Fills the form with an example.
        LoadExample,
        /// Removes all values of the form.
        ClearForm,
        /// Copies the first value of the result.
        CopyResult,
        /// Adds the tool to the favorites, or removes it.
        ToggleFavorite,
        /// Selects the next mode of the tool.
        NextMode,
        /// Selects the previous mode of the tool.
        PreviousMode,
        /// Moves the selection to the next row of the list.
        SelectNext,
        /// Moves the selection to the previous row of the list.
        SelectPrevious,
        /// Opens the selected row of the list.
        Confirm,
        /// Writes the changes into the file.
        Save,
        /// Writes the content into another file.
        SaveAs,
        /// Finds rows or a text in the result, or bytes in the file.
        Find,
        /// Selects the next place of the search.
        FindNext,
        /// Selects the previous place of the search.
        FindPrevious,
        /// Goes to a position in the file.
        GoTo,
        /// Takes back the last change of the bytes.
        UndoBytes,
        /// Repeats the last change of the bytes that the user took back.
        RedoBytes,
        /// Moves from the numbers to the characters, and then to the next control.
        NextSide,
        /// Moves from the characters to the numbers, and then to the previous control.
        PreviousSide,
    ]
);

/// Registers the commands that work without a window, the keys, and the menus.
pub fn init(cx: &mut App) {
    // A dialog has the focus outside the window content, so the handler gets its keys.
    // AppKit asks `QuitQuestion` before the app quits.
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &OpenWebsite, cx| cx.open_url(WEBSITE));

    let window = Some(WINDOW_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("cmd-,", ShowSettings, window),
        KeyBinding::new("cmd-/", ShowKeys, window),
        KeyBinding::new("cmd-w", CloseWindow, window),
        KeyBinding::new("cmd-m", Minimize, window),
        KeyBinding::new("cmd-k", FindTool, window),
        KeyBinding::new("cmd-n", ShowStart, window),
        KeyBinding::new("shift-cmd-v", FillFromClipboard, window),
        KeyBinding::new("cmd-\\", ToggleSidebar, window),
        KeyBinding::new("alt-cmd-f", FocusSidebar, window),
        KeyBinding::new("alt-cmd-w", ToggleWrap, window),
        KeyBinding::new("cmd-=", LargerText, window),
        // The key that types a plus sign needs Shift on most keyboards.
        KeyBinding::new("cmd-+", LargerText, window),
        KeyBinding::new("cmd--", SmallerText, window),
        KeyBinding::new("cmd-0", ResetTextSize, window),
        KeyBinding::new("cmd-enter", RunTool, window),
        KeyBinding::new("cmd-.", StopTool, window),
        KeyBinding::new("alt-cmd-e", LoadExample, window),
        KeyBinding::new("shift-cmd-backspace", ClearForm, window),
        KeyBinding::new("shift-cmd-c", CopyResult, window),
        KeyBinding::new("cmd-d", ToggleFavorite, window),
        KeyBinding::new("ctrl-tab", NextMode, window),
        KeyBinding::new("ctrl-shift-tab", PreviousMode, window),
    ]);
    // The library uses the key for another command in a field.
    cx.bind_keys([KeyBinding::new("cmd-.", StopTool, Some("Kogu > Input"))]);

    let value = Some(VALUE_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("down", SelectNext, value),
        KeyBinding::new("up", SelectPrevious, value),
        KeyBinding::new("enter", Confirm, value),
        KeyBinding::new("cmd-v", input::Paste, value),
        KeyBinding::new("backspace", RemoveValue, value),
        KeyBinding::new("delete", RemoveValue, value),
        KeyBinding::new("escape", RemoveValue, value),
    ]);
    bind_hex_keys(cx);
    crate::ui::repeats::init(cx);
    cx.set_menus(menus());
}

fn bind_hex_keys(cx: &mut App) {
    // The search of a field opens only if no result has something to find.
    let fields = format!("{INPUTS_CONTEXT} > Input");
    cx.bind_keys([KeyBinding::new("cmd-f", Find, Some(&fields))]);
    // A field in the editor uses some of the keys for other commands.
    for context in [WINDOW_CONTEXT, "KoguHex > Input"].map(Some) {
        cx.bind_keys([
            KeyBinding::new("cmd-s", Save, context),
            KeyBinding::new("shift-cmd-s", SaveAs, context),
            KeyBinding::new("cmd-f", Find, context),
            KeyBinding::new("cmd-g", FindNext, context),
            KeyBinding::new("shift-cmd-g", FindPrevious, context),
            KeyBinding::new("cmd-l", GoTo, context),
        ]);
    }
    let bytes = Some(BYTES_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("tab", NextSide, bytes),
        KeyBinding::new("shift-tab", PreviousSide, bytes),
        KeyBinding::new("cmd-z", UndoBytes, bytes),
        KeyBinding::new("shift-cmd-z", RedoBytes, bytes),
        KeyBinding::new("cmd-x", input::Cut, bytes),
        KeyBinding::new("cmd-c", input::Copy, bytes),
        KeyBinding::new("cmd-v", input::Paste, bytes),
        KeyBinding::new("cmd-a", input::SelectAll, bytes),
    ]);
}

/// Returns the keys of a command, such as `⇧⌘V`, in some contexts, such as `Kogu KoguBytes`.
pub fn key_text(action: &dyn Action, contexts: &str, window: &Window) -> Option<SharedString> {
    let contexts = KeyContext::parse(contexts).ok()?;
    let binding = window.highest_precedence_binding_for_action_in_context(action, contexts)?;
    let keys = binding.keystrokes().iter().map(|key| {
        Kbd::format(&Keystroke {
            modifiers: *key.modifiers(),
            key: key.key().into(),
            key_char: None,
        })
    });
    Some(keys.collect::<Vec<_>>().join(" ").into())
}

/// Returns a click handler that runs `action`. Buttons, menus, and keys therefore share
/// one implementation.
pub fn dispatch(
    action: impl Action + Clone,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx)
}

fn menus() -> Vec<Menu> {
    let menu = |name: &'static str, items: Vec<MenuItem>| Menu::new(name).items(items);
    vec![
        menu(
            "Kogu",
            vec![
                MenuItem::action("About Kogu", About),
                MenuItem::separator(),
                MenuItem::action("Settings…", ShowSettings),
                MenuItem::separator(),
                MenuItem::os_submenu("Services", SystemMenuType::Services),
                MenuItem::separator(),
                MenuItem::action("Hide Kogu", Hide),
                MenuItem::action("Hide Others", HideOthers),
                MenuItem::action("Show All", ShowAll),
                MenuItem::separator(),
                MenuItem::action("Quit Kogu", Quit),
            ],
        ),
        menu(
            "File",
            vec![
                MenuItem::action("New Value", ShowStart),
                MenuItem::action("Find a Tool…", FindTool),
                MenuItem::separator(),
                MenuItem::action("Save", Save),
                MenuItem::action("Save As…", SaveAs),
                MenuItem::separator(),
                MenuItem::action("Close Window", CloseWindow),
            ],
        ),
        menu(
            "Edit",
            vec![
                MenuItem::os_action("Undo", input::Undo, OsAction::Undo),
                MenuItem::os_action("Redo", input::Redo, OsAction::Redo),
                MenuItem::separator(),
                MenuItem::os_action("Cut", input::Cut, OsAction::Cut),
                MenuItem::os_action("Copy", input::Copy, OsAction::Copy),
                MenuItem::os_action("Paste", input::Paste, OsAction::Paste),
                MenuItem::action("New Value from Clipboard", FillFromClipboard),
                MenuItem::os_action("Select All", input::SelectAll, OsAction::SelectAll),
                MenuItem::separator(),
                MenuItem::action("Find…", Find),
                MenuItem::action("Find Next", FindNext),
                MenuItem::action("Find Previous", FindPrevious),
                MenuItem::action("Go to…", GoTo),
                MenuItem::separator(),
                MenuItem::action("Copy Result", CopyResult),
            ],
        ),
        menu(
            "View",
            vec![
                MenuItem::action("Show or Hide Sidebar", ToggleSidebar),
                MenuItem::action("Go to Sidebar", FocusSidebar),
                MenuItem::separator(),
                MenuItem::submenu(menu(
                    "Appearance",
                    vec![
                        MenuItem::action("Match macOS", MatchSystem),
                        MenuItem::action("Light", UseLight),
                        MenuItem::action("Dark", UseDark),
                    ],
                )),
                MenuItem::action("Wrap or Unwrap Lines", ToggleWrap),
                MenuItem::separator(),
                MenuItem::action("Larger Text", LargerText),
                MenuItem::action("Smaller Text", SmallerText),
                MenuItem::action("Original Text Size", ResetTextSize),
            ],
        ),
        menu(
            "Tool",
            vec![
                MenuItem::action("Run", RunTool),
                MenuItem::action("Stop", StopTool),
                MenuItem::separator(),
                MenuItem::action("Next Mode", NextMode),
                MenuItem::action("Previous Mode", PreviousMode),
                MenuItem::separator(),
                MenuItem::action("Load Example", LoadExample),
                MenuItem::action("Clear", ClearForm),
                MenuItem::separator(),
                MenuItem::action("Add or Remove Favorite", ToggleFavorite),
            ],
        ),
        menu(
            "Window",
            vec![
                MenuItem::action("Minimize", Minimize),
                MenuItem::action("Zoom", Zoom),
            ],
        ),
        menu(
            "Help",
            vec![
                MenuItem::action("Keyboard Shortcuts", ShowKeys),
                MenuItem::action("Kogu on GitHub", OpenWebsite),
            ],
        ),
    ]
}
