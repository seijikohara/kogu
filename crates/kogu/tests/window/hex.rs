//! Edits the bytes of temporary files.

use std::{
    fs,
    path::{Path, PathBuf},
};

use gpui_kit::{
    ExternalPaths, MouseButton, ScrollDelta, TestAppContext, point, px,
    test::{TestEventExt as _, TestWindowExt as _},
};
use kogu::{
    settings::Values,
    ui::hex::{Bar, HexView, Side},
    work::Held,
};
use kogu_files::hex::HexEditor;
use kogu_tool::{Input, Tool};
use tempfile::TempDir;

use super::{DELAY, Desk, tools};

const NAME: &str = "data.bin";

/// The bytes 0, 1, 2, and so on.
pub fn rising(count: usize) -> Vec<u8> {
    (0..count).map(|index| index as u8).collect()
}

pub fn write(folder: &TempDir, name: &str, bytes: &[u8]) -> PathBuf {
    // macOS has a link in the path of the temporary folder.
    let path = fs::canonicalize(folder.path()).unwrap().join(name);
    fs::write(&path, bytes).unwrap();
    path
}

impl<'a> Desk<'a> {
    /// Opens a file in the editor.
    pub fn hex(cx: &'a mut TestAppContext, bytes: &[u8]) -> (Self, TempDir, PathBuf) {
        let mut tools = tools::all();
        tools.push(Box::new(HexEditor) as Box<dyn Tool>);
        let mut desk = Self::with(tools, Values::default(), cx);
        let folder = TempDir::new().unwrap();
        let path = write(&folder, NAME, bytes);
        desk.open("hex");
        desk.edit_file(&path);
        (desk, folder, path)
    }

    pub fn edit_file(&mut self, path: &Path) {
        self.fill("source", vec![path.to_path_buf()]);
        self.act(|_, _| {});
    }

    pub fn view<R>(&mut self, read: impl FnOnce(&HexView) -> R) -> R {
        let page = self.page();
        self.cx.update(|cx| {
            let hex = page.read(cx).hex(cx).expect("the editor has a file");
            read(hex.read(cx))
        })
    }

    pub fn bytes(&mut self) -> Vec<u8> {
        self.view(|view| {
            let content = view.content().unwrap();
            content.read(0..content.len()).unwrap()
        })
    }

    pub fn selection(&mut self) -> (u64, u64) {
        let selection = self.view(HexView::selection);
        (selection.anchor, selection.head)
    }

    pub fn status(&mut self) -> String {
        self.view(|view| view.message().unwrap_or_default().to_owned())
    }

    pub fn press_all(&mut self, keys: &[&str]) {
        for key in keys {
            self.press(key);
        }
    }

    /// Checks that the list of commands does not have a command.
    pub fn hides(&mut self, command: &str) {
        self.search(&command.to_lowercase());
        assert!(!self.lists(command), "{command}");
        // The first Escape removes the text of the search.
        self.press_all(&["escape", "escape"]);
        assert!(!self.has_dialog());
    }

    pub fn write_text(&mut self, text: &str) {
        self.act(|window, cx| window.input(text, cx));
    }

    /// Returns the value with the name in the panel.
    fn number(&mut self, name: &str) -> Option<String> {
        let page = self.page();
        self.start(|_, _| {});
        self.cx.update(|cx| {
            let view = page.read(cx).hex(cx)?.read(cx).values().read(cx);
            view.report()?.fact(name).map(str::to_owned)
        })
    }

    pub fn clipboard(&mut self) -> String {
        let item = self.cx.read_from_clipboard();
        item.and_then(|item| item.text()).unwrap_or_default()
    }

    pub fn set_clipboard(&mut self, text: &str) {
        let item = gpui_kit::ClipboardItem::new_string(text.to_owned());
        self.cx.write_to_clipboard(item);
    }
}

#[gpui_kit::test]
fn the_editor_shows_the_bytes_of_a_file(cx: &mut TestAppContext) {
    let (mut desk, _folder, path) = Desk::hex(cx, b"Hello, world!\n\0\xff and more");
    assert!(desk.has("hex-editor") && !desk.has("source-field"));
    let numbers = "48 65 6c 6c 6f 2c 20 77  6f 72 6c 64 21 0a 00 ff";
    let row = format!("00000000  {numbers}  Hello, world!···");
    assert_eq!(desk.label(("hex-row", 0_u64)), row);
    assert_eq!(desk.view(|view| view.path().map(PathBuf::from)), Some(path));
    assert_eq!(desk.number("UInt8").as_deref(), Some("72"));
    assert_eq!(desk.number("UInt16").as_deref(), Some("25928"));
    desk.click("order-big");
    assert_eq!(desk.number("UInt16").as_deref(), Some("18533"));
    assert_eq!(desk.number("Character").as_deref(), Some("H (U+0048)"));
    assert_eq!(desk.number("Selection").as_deref(), Some("1 byte"));
}

#[gpui_kit::test]
fn the_page_explains_a_file_that_it_cannot_open(cx: &mut TestAppContext) {
    let (mut desk, folder, path) = Desk::hex(cx, b"abc");
    desk.press("shift-cmd-backspace");
    assert!(!desk.has("hex-editor"));
    desk.edit_file(&folder.path().join("missing"));
    assert!(desk.has("problem") && !desk.has("hex-editor"));
    desk.edit_file(&path);
    assert!(desk.has("hex-editor"));
    // A failure keeps the file of the editor.
    desk.edit_file(&folder.path().join("missing"));
    assert_eq!(desk.bytes(), b"abc");
    assert_eq!(desk.input().paths("source"), [path]);
}

#[gpui_kit::test]
fn the_pointer_and_the_keys_select_bytes(cx: &mut TestAppContext) {
    let (mut desk, _folder, _) = Desk::hex(cx, &rising(100));
    desk.press_all(&["right", "right", "down"]);
    assert_eq!(desk.selection(), (18, 18));
    desk.press_all(&["shift-right", "shift-down"]);
    assert_eq!(desk.selection(), (18, 35));
    desk.press("escape");
    assert_eq!(desk.selection(), (35, 35));
    desk.press("cmd-left");
    assert_eq!(desk.selection(), (32, 32));
    desk.press("cmd-a");
    assert_eq!(desk.selection(), (0, 99));
    desk.press("cmd-down");
    assert_eq!(
        desk.selection(),
        (100, 100),
        "a new byte fits after the last one"
    );
    desk.press("down");
    desk.press("cmd-up");
    assert_eq!(desk.selection(), (0, 0));

    // A click on both sides, and a drag.
    let row = desk.start(|window, _| window.find(("hex-row", 1_u64)).bounds());
    let left = row.origin + point(row.size.width * 0.135, row.size.height / 2.);
    let right = row.origin + point(row.size.width - px(2.), row.size.height / 2.);
    desk.act(|window, cx| {
        window.pointer_move(right, None, cx);
        window.pointer_down(right, MouseButton::Left, cx);
        window.pointer_up(right, MouseButton::Left, cx);
    });
    assert_eq!(desk.selection(), (31, 31));
    assert_eq!(desk.view(HexView::side), Side::Text);
    desk.act(|window, cx| {
        window.pointer_move(left, None, cx);
        window.pointer_down(left, MouseButton::Left, cx);
    });
    let (start, _) = desk.selection();
    assert!((16..18).contains(&start));
    assert_eq!(desk.view(HexView::side), Side::Hex);
    let below = left + point(px(0.), row.size.height * 2.);
    desk.act(|window, cx| {
        window.pointer_move(below, Some(MouseButton::Left), cx);
    });
    desk.act(|window, cx| window.pointer_up(below, MouseButton::Left, cx));
    assert_eq!(desk.selection(), (start, start + 32));
}

#[gpui_kit::test]
fn the_tab_key_changes_the_side(cx: &mut TestAppContext) {
    let (mut desk, _folder, _) = Desk::hex(cx, b"abc");
    desk.press("tab");
    assert_eq!(desk.view(HexView::side), Side::Text);
    desk.write_text("é");
    assert_eq!(desk.bytes(), "éc".as_bytes());
    desk.press("shift-tab");
    assert_eq!(desk.view(HexView::side), Side::Hex);
    desk.write_text("41");
    assert_eq!(desk.bytes(), "éA".as_bytes());
    // The next key leaves the bytes.
    desk.press_all(&["tab", "tab"]);
    desk.write_text("z");
    assert_eq!(desk.bytes(), "éA".as_bytes());
}

#[gpui_kit::test]
fn two_digits_replace_a_byte(cx: &mut TestAppContext) {
    let (mut desk, _folder, _) = Desk::hex(cx, b"abc");
    desk.write_text("4");
    assert_eq!(desk.bytes(), b"abc");
    assert!(desk.has("hex-digit"));
    desk.write_text("8");
    assert_eq!(desk.bytes(), b"Hbc");
    assert!(!desk.has("hex-digit"));
    assert_eq!(desk.selection(), (1, 1));
    desk.write_text("g");
    assert_eq!(desk.status(), "“g” is not a hexadecimal digit.");
    // The first digit disappears before a byte.
    desk.write_text("4");
    desk.press("backspace");
    assert_eq!(desk.selection(), (1, 1));
    desk.press("backspace");
    assert_eq!((desk.selection(), desk.bytes()), ((0, 0), b"Hbc".to_vec()));
    desk.press("delete");
    assert_eq!(desk.status(), "Select “Insert” to remove bytes.");
    desk.press("cmd-down");
    desk.write_text("21");
    assert_eq!(desk.bytes(), b"Hbc!");
}

#[gpui_kit::test]
fn the_insert_mode_moves_the_later_bytes(cx: &mut TestAppContext) {
    let (mut desk, _folder, _) = Desk::hex(cx, b"abcd");
    desk.click("typing-insert");
    desk.act(|window, cx| window.click("hex-grid", cx));
    desk.press_all(&["shift-tab", "cmd-up"]);
    desk.write_text("41 42");
    assert_eq!(desk.bytes(), b"ABabcd");
    desk.press("backspace");
    desk.press("delete");
    assert_eq!(desk.bytes(), b"Abcd");
    assert_eq!(desk.selection(), (1, 1));
    // New bytes replace a selection, and one undo restores it.
    desk.press("shift-right");
    desk.write_text("7a");
    assert_eq!(desk.bytes(), b"Azd");
    desk.press("cmd-z");
    assert_eq!(desk.bytes(), b"Abcd");
    assert_eq!(desk.selection(), (1, 2));
    desk.press("shift-cmd-z");
    assert_eq!(desk.bytes(), b"Azd");
}

#[gpui_kit::test]
fn an_undo_returns_to_the_file(cx: &mut TestAppContext) {
    let (mut desk, _folder, _) = Desk::hex(cx, b"abc");
    desk.write_text("4142");
    assert!(desk.view(HexView::is_changed));
    desk.press_all(&["cmd-z", "cmd-z"]);
    assert_eq!(desk.bytes(), b"abc");
    assert!(!desk.view(|view| view.is_changed() || view.can_undo()));
    desk.press_all(&["cmd-z", "shift-cmd-z", "shift-cmd-z", "shift-cmd-z"]);
    assert_eq!(desk.bytes(), b"ABc");
    // The same byte is no change.
    desk.press("cmd-up");
    desk.write_text("41");
    desk.press("cmd-z");
    assert_eq!(desk.bytes(), b"Abc");
}

#[gpui_kit::test]
fn the_side_decides_the_format_of_the_clipboard(cx: &mut TestAppContext) {
    let (mut desk, _folder, _) = Desk::hex(cx, b"abcdef");
    desk.press_all(&["shift-right", "cmd-c"]);
    assert_eq!(desk.clipboard(), "61 62");
    desk.press_all(&["tab", "shift-cmd-c"]);
    assert_eq!(desk.clipboard(), "ab");
    desk.set_clipboard("41 42");
    desk.press("cmd-v");
    assert_eq!(desk.bytes(), b"41 42f");
    desk.press_all(&["shift-tab", "cmd-up", "cmd-v"]);
    assert_eq!(desk.bytes(), b"AB 42f");
    desk.set_clipboard("wrong");
    desk.press("cmd-v");
    assert_eq!(desk.bytes(), b"AB 42f");
    assert!(desk.status().contains("is not a hexadecimal digit."));
    desk.press("cmd-x");
    assert_eq!(desk.status(), "Select “Insert” to remove bytes.");
}

#[gpui_kit::test]
fn the_search_finds_a_text_and_numbers(cx: &mut TestAppContext) {
    let (mut desk, _folder, _) = Desk::hex(cx, b"one two ONE two \x01\x02");
    desk.press("cmd-f");
    assert_eq!(desk.view(HexView::bar), Some(Bar::Find));
    desk.write_text("two");
    desk.press("enter");
    assert_eq!(desk.selection(), (4, 6));
    desk.press("enter");
    assert_eq!(desk.selection(), (12, 14));
    desk.press("cmd-g");
    assert_eq!(desk.selection(), (4, 6));
    assert_eq!(desk.status(), "The search continued from the start.");
    desk.press("shift-cmd-g");
    assert_eq!(desk.selection(), (12, 14));

    desk.press("cmd-a");
    desk.write_text("One");
    desk.press("enter");
    let nothing = "There is no such place in the file.";
    assert_eq!(
        desk.view(|view| view.bar_problem().map(str::to_owned))
            .as_deref(),
        Some(nothing)
    );
    desk.click("find-case");
    desk.act(|window, cx| window.click("hex-needle", cx));
    desk.press("enter");
    assert_eq!(desk.selection(), (0, 2));

    desk.click("find-hex");
    desk.press("cmd-f");
    desk.write_text("01 02");
    desk.press("enter");
    assert_eq!(desk.selection(), (16, 17));
    desk.press("cmd-a");
    desk.write_text("0x");
    desk.press("enter");
    assert!(desk.has("hex-bar-problem"));
    desk.press("escape");
    assert_eq!(desk.view(HexView::bar), None);
    desk.press("left");
    assert_eq!(desk.selection(), (16, 16), "the bytes have the focus");
}

#[gpui_kit::test]
fn the_user_stops_a_long_search(cx: &mut TestAppContext) {
    let (mut desk, _folder, _) = Desk::hex(cx, &vec![0; 3_000_000]);
    let held = desk.cx.update(Held::install);
    desk.press("cmd-f");
    desk.write_text("x");
    desk.press("enter");
    assert!(desk.has("hex-stop"));
    desk.press("cmd-.");
    assert!(held.run_next());
    desk.wait(DELAY);
    assert_eq!(desk.status(), "The search stopped.");
    assert!(!desk.has("hex-stop"));
}

#[gpui_kit::test]
fn the_user_goes_to_a_position(cx: &mut TestAppContext) {
    let (mut desk, _folder, _) = Desk::hex(cx, &rising(5_000));
    assert!(!desk.has(("hex-row", 256_u64)));
    desk.press("cmd-l");
    desk.write_text("0x1000");
    desk.press("enter");
    assert_eq!(desk.selection(), (4_096, 4_096));
    assert!(desk.has(("hex-row", 256_u64)) && !desk.has("hex-bar"));
    desk.press("cmd-l");
    desk.write_text("9999");
    desk.press("enter");
    assert!(desk.has("hex-bar-problem"));
    assert_eq!(desk.selection(), (4_096, 4_096));
    // The wheel moves the rows, and the position stays.
    desk.act(|window, cx| {
        window.scroll(
            "hex-grid",
            ScrollDelta::Pixels(point(px(0.), px(9_000.))),
            cx,
        );
    });
    assert!(desk.has(("hex-row", 0_u64)));
    assert_eq!(desk.selection(), (4_096, 4_096));
}

#[gpui_kit::test]
fn a_save_writes_the_file(cx: &mut TestAppContext) {
    let (mut desk, folder, path) = Desk::hex(cx, b"abc");
    fs::hard_link(&path, folder.path().join("first")).unwrap();
    fs::hard_link(&path, folder.path().join("second")).unwrap();
    desk.press("cmd-s");
    assert_eq!(desk.status(), "The file has no changes.");
    desk.write_text("41");
    assert_eq!(fs::read(&path).unwrap(), b"abc");
    desk.press("cmd-s");
    assert_eq!(fs::read(&path).unwrap(), b"Abc");
    let names = "The file has 2 other names, which keep the old content.";
    assert_eq!(desk.status(), format!("Saved data.bin. {names}"));
    assert!(!desk.view(HexView::is_changed));
    // The steps before the save are still there.
    desk.press("cmd-z");
    assert_eq!(desk.bytes(), b"abc");
    assert!(desk.view(HexView::is_changed));
}

#[gpui_kit::test]
fn a_save_with_another_name_changes_the_file(cx: &mut TestAppContext) {
    let (mut desk, folder, path) = Desk::hex(cx, b"abc");
    desk.write_text("41");
    let copy = fs::canonicalize(folder.path()).unwrap().join("copy.bin");
    desk.press("shift-cmd-s");
    let target = copy.clone();
    desk.cx.simulate_new_path_selection(move |_| Some(target));
    desk.wait(DELAY);
    assert_eq!(fs::read(&copy).unwrap(), b"Abc");
    assert_eq!(fs::read(&path).unwrap(), b"abc");
    assert_eq!(
        desk.view(|view| view.path().map(PathBuf::from)),
        Some(copy.clone())
    );
    assert_eq!(desk.input().paths("source"), [copy]);
}

#[gpui_kit::test]
fn the_editor_notices_a_change_of_another_program(cx: &mut TestAppContext) {
    let (mut desk, _folder, path) = Desk::hex(cx, b"abc");
    fs::write(&path, b"other").unwrap();
    desk.write_text("41");
    desk.press("cmd-s");
    let problem = desk.view(|view| view.problem().map(|problem| problem.message.clone()));
    assert_eq!(
        problem.as_deref(),
        Some("Another program changed data.bin.")
    );
    assert_eq!(fs::read(&path).unwrap(), b"other");
    assert!(desk.has("trouble-save-as"));
    desk.click("trouble-reopen");
    assert!(desk.has_dialog());
    desk.click("cancel");
    assert!(desk.view(HexView::is_changed));
    desk.click("trouble-reopen");
    desk.click("perform");
    assert_eq!(desk.bytes(), b"other");
    assert!(!desk.has("hex-trouble"));

    // Without changes, the editor only opens the file again.
    fs::write(&path, b"third one").unwrap();
    let page = desk.page();
    desk.act(|window, cx| {
        let hex = page.read(cx).hex(cx).unwrap().clone();
        hex.update(cx, |hex, cx| hex.check_file(window, cx));
    });
    assert!(desk.has("hex-trouble") && !desk.has("trouble-save-as"));
    // The check also fails for a file that the app cannot read again.
    let message = desk.view(|view| view.problem().map(|problem| problem.message.clone()));
    assert_eq!(
        message.as_deref(),
        Some("Kogu cannot confirm that data.bin still has the opened content.")
    );
    desk.click("trouble-reopen");
    assert_eq!(desk.bytes(), b"third one");
}

#[gpui_kit::test]
fn the_editor_asks_before_it_loses_changes(cx: &mut TestAppContext) {
    let (mut desk, folder, path) = Desk::hex(cx, b"abc");
    let other = write(&folder, "other.bin", b"xyz");
    desk.write_text("4142");
    // Another tool keeps the changes.
    desk.open("upper");
    desk.open("hex");
    assert_eq!(desk.bytes(), b"ABc");

    let input = Input::new("").with("source", vec![other.clone()]);
    let next = input.clone();
    desk.shell(|shell, window, cx| shell.open_tool("hex", Some(next), window, cx));
    assert!(desk.has_dialog());
    let loss = desk.view(|view| view.unsaved().unwrap().0);
    assert_eq!(
        loss,
        "The file data.bin has 1 change that is not on the disk."
    );
    desk.click("cancel");
    assert_eq!(desk.bytes(), b"ABc");
    assert_eq!(desk.input().paths("source"), std::slice::from_ref(&path));

    desk.press("cmd-w");
    assert!(desk.has_dialog(), "the window asks before it closes");
    desk.click("cancel");

    desk.shell(|shell, window, cx| shell.open_tool("hex", Some(input), window, cx));
    desk.click("perform");
    assert_eq!(desk.bytes(), b"xyz");
    assert_eq!(desk.input().paths("source"), [other]);
    assert_eq!(fs::read(&path).unwrap(), b"abc");
}

#[gpui_kit::test]
fn a_dropped_file_replaces_the_file(cx: &mut TestAppContext) {
    let (mut desk, folder, _) = Desk::hex(cx, b"abc");
    let other = write(&folder, "other.bin", b"xyz");
    let paths = ExternalPaths([other].into_iter().collect());
    desk.act(|window, cx| {
        let place = window.find("hex-grid").bounds().center();
        for event in [
            gpui_kit::FileDropEvent::Entered {
                position: place,
                paths,
            },
            gpui_kit::FileDropEvent::Pending { position: place },
            gpui_kit::FileDropEvent::Submit { position: place },
        ] {
            window.dispatch_event(gpui_kit::PlatformInput::FileDrop(event), cx);
        }
    });
    assert_eq!(desk.bytes(), b"xyz");
}

#[gpui_kit::test]
fn another_tool_gets_the_selected_bytes(cx: &mut TestAppContext) {
    let (mut desk, _folder, _) = Desk::hex(cx, b"abc\xff");
    desk.press("shift-right");
    desk.click("use-text");
    assert!(
        desk.has_dialog(),
        "the palette shows the tools for the text"
    );
    desk.press("escape");
    desk.press("cmd-down");
    desk.press_all(&["left", "shift-left"]);
    assert_eq!(desk.selection(), (3, 2));
    let is_disabled = desk.start(|window, _| window.find("use-text").disabled());
    assert_eq!(is_disabled, Some(true), "the bytes are not UTF-8");
    desk.click("use-hex");
    assert!(desk.has_dialog());
}

#[gpui_kit::test]
fn a_narrow_window_shows_8_bytes_in_a_row(cx: &mut TestAppContext) {
    let (mut desk, _folder, _) = Desk::hex(cx, &rising(64));
    let window = desk.window;
    desk.cx
        .simulate_window_resize(window, gpui_kit::size(px(600.), px(780.)));
    desk.act(|_, _| {});
    desk.act(|_, _| {});
    let (row, grid, panel) = desk.start(|window, _| {
        let of = |id: &'static str| window.find(id).bounds();
        let row = window.find(("hex-row", 1_u64)).label().map(str::to_owned);
        (row, of("hex-grid"), of("hex-values"))
    });
    assert_eq!(row.unwrap(), "00000008  08 09 0a 0b 0c 0d 0e 0f  ········");
    assert!(grid.bottom() <= panel.top());
    desk.press("down");
    assert_eq!(desk.selection(), (8, 8));
}

#[gpui_kit::test]
fn the_buttons_undo_and_redo_a_change(cx: &mut TestAppContext) {
    let (mut desk, _folder, _) = Desk::hex(cx, b"abc");
    let is_enabled = |desk: &mut Desk<'_>, id: &'static str| {
        desk.start(move |window, _| window.find(id).disabled() != Some(true))
    };
    assert!(!is_enabled(&mut desk, "hex-undo") && !is_enabled(&mut desk, "hex-redo"));
    desk.write_text("ff");
    assert!(is_enabled(&mut desk, "hex-undo") && !is_enabled(&mut desk, "hex-redo"));
    desk.click("hex-undo");
    assert_eq!(desk.bytes(), b"abc");
    assert!(!is_enabled(&mut desk, "hex-undo") && is_enabled(&mut desk, "hex-redo"));
    desk.click("hex-redo");
    assert_eq!(desk.bytes(), b"\xffbc");
}

#[gpui_kit::test]
fn the_list_of_commands_operates_the_editor(cx: &mut TestAppContext) {
    let (mut desk, _folder, path) = Desk::hex(cx, b"abc");
    // Each command is in the list only while it has an effect.
    for name in ["Save", "Undo", "Redo"] {
        desk.hides(name);
    }
    desk.write_text("ff");
    // The field of the search has its own undo.
    desk.press("cmd-f");
    desk.write_text("x");
    desk.search("undo");
    desk.press("enter");
    assert_eq!(desk.bytes(), b"abc");
    desk.search("redo");
    desk.press("enter");
    assert_eq!(desk.bytes(), b"\xffbc");
    desk.search("save");
    assert!(desk.lists("Save as…"));
    desk.press("enter");
    assert_eq!(fs::read(&path).unwrap(), b"\xffbc");
    desk.search("go to…");
    desk.press("enter");
    assert_eq!(desk.view(HexView::bar), Some(Bar::GoTo));

    desk.open("letters");
    for name in ["Save as…", "Find next", "Find previous", "Go to…"] {
        desk.hides(name);
    }
}
