//! The lists of files and folders.

use std::fs;

use gpui_kit::{ClipboardEntry, ClipboardItem, Image, ImageFormat};
use kogu_tool::Wants;

use super::*;

fn files(_: &Input) -> Vec<Field> {
    vec![Field::paths("files", "Files", Wants::Files)]
}

fn folder(_: &Input) -> Vec<Field> {
    vec![Field::paths("folder", "Folder", Wants::Folder)]
}

fn images(_: &Input) -> Vec<Field> {
    vec![Field::paths("files", "Images", Wants::Files).or_picture()]
}

/// Puts an image into the clipboard of the tests.
fn copy_picture(desk: &mut Desk<'_>) {
    let image = Image::from_bytes(ImageFormat::Png, vec![7; 1500]);
    desk.act(|_, cx| cx.write_to_clipboard(ClipboardItem::new_image(&image)));
}

fn copy_files(desk: &mut Desk<'_>, paths: &[PathBuf]) {
    let paths = ExternalPaths(paths.iter().cloned().collect());
    let entries = vec![ClipboardEntry::ExternalPaths(paths)];
    desk.act(|_, cx| cx.write_to_clipboard(ClipboardItem { entries }));
}

/// Creates a folder with the files `a`, `b`, and `c`.
fn disk() -> (tempfile::TempDir, [PathBuf; 3]) {
    let folder = tempfile::tempdir().unwrap();
    let files = ["a", "b", "c"].map(|name| folder.path().join(name));
    for file in &files {
        fs::write(file, "text").unwrap();
    }
    (folder, files)
}

#[gpui_kit::test]
fn dropped_files_get_into_the_list(cx: &mut TestAppContext) {
    let (folder, [a, b, c]) = disk();
    let mut desk = Desk::new(files, cx);
    desk.drop_on("files-field", &[a.clone(), folder.path().to_owned()]);
    assert_eq!(desk.input().paths("files"), std::slice::from_ref(&a));
    assert_eq!(
        desk.notices(),
        1,
        "the form explains why the folder is missing"
    );
    assert_eq!(desk.events(), [FormEvent::Changed]);

    // A file is in the list only once.
    desk.drop_on("files-field", &[b.clone(), a.clone(), c.clone()]);
    assert_eq!(desk.input().paths("files"), [a, b, c]);
}

#[gpui_kit::test]
fn a_dropped_folder_replaces_the_earlier_one(cx: &mut TestAppContext) {
    let (first, [file, _, _]) = disk();
    let (second, _) = disk();
    let (first, second) = (first.path().to_owned(), second.path().to_owned());
    let mut desk = Desk::new(folder, cx);
    desk.drop_on("folder-field", std::slice::from_ref(&first));
    desk.drop_on("folder-field", std::slice::from_ref(&second));
    assert_eq!(desk.input().paths("folder"), std::slice::from_ref(&second));

    desk.drop_on("folder-field", &[file]);
    assert_eq!(desk.notices(), 1);
    desk.drop_on("folder-field", &[first, second.clone()]);
    assert_eq!(desk.notices(), 1, "the field takes one folder");
    assert_eq!(desk.input().paths("folder"), [second]);
}

#[gpui_kit::test]
fn the_panel_shows_the_wanted_type(cx: &mut TestAppContext) {
    let (disk, _) = disk();
    let mut desk = Desk::new(folder, cx);
    desk.click("folder-choose");
    let chosen = disk.path().to_owned();
    desk.cx.simulate_path_prompt_response(|options| {
        assert!(!options.files && options.directories && !options.multiple);
        Some(vec![chosen])
    });
    desk.act(|_, _| {});
    assert_eq!(desk.input().paths("folder"), [disk.path().to_owned()]);

    // The path stays if the user cancels the panel.
    desk.click("folder-choose");
    desk.cx.simulate_path_prompt_response(|_| None);
    desk.act(|_, _| {});
    assert_eq!(desk.input().paths("folder").len(), 1);
    assert_eq!(desk.notices(), 0);
}

#[gpui_kit::test]
fn the_keyboard_removes_files(cx: &mut TestAppContext) {
    let (_folder, [a, b, c]) = disk();
    let paths = vec![a.clone(), b.clone(), c.clone()];
    let mut desk = Desk::with_input(files, Input::default().with("files", paths), cx);
    desk.focus("files");
    desk.press("down down backspace");
    assert_eq!(desk.input().paths("files"), [a.clone(), c.clone()]);
    // The selection moves to the next file.
    desk.press("backspace");
    assert_eq!(desk.input().paths("files"), [a]);
    desk.press("delete backspace");
    assert!(desk.input().paths("files").is_empty());
    assert_eq!(desk.events(), [FormEvent::Changed; 3]);
    desk.press("cmd-enter");
    assert_eq!(desk.events(), [FormEvent::Submit]);
}

#[gpui_kit::test]
fn the_buttons_remove_files(cx: &mut TestAppContext) {
    let (_folder, [a, b, c]) = disk();
    let paths = vec![a.clone(), b, c.clone()];
    let mut desk = Desk::with_input(files, Input::default().with("files", paths), cx);
    desk.click("files-remove-1");
    assert_eq!(desk.input().paths("files"), [a, c]);
    desk.click("files-clear");
    assert!(desk.input().paths("files").is_empty());
}

#[gpui_kit::test]
fn a_pasted_image_and_files_replace_each_other(cx: &mut TestAppContext) {
    let (_folder, [a, b, _]) = disk();
    let mut desk = Desk::new(images, cx);
    copy_picture(&mut desk);
    desk.click("files-paste");
    let picture = desk.input().picture("files").cloned();
    assert_eq!(picture.as_deref(), Some(&[7; 1500][..]));
    let row = desk.act(|window, _| window.find("files-path-0").label().map(str::to_owned));
    assert_eq!(row.as_deref(), Some("Pasted image, 1.50 KB"));

    copy_files(&mut desk, std::slice::from_ref(&a));
    desk.press("cmd-v");
    assert_eq!(desk.input().paths("files"), std::slice::from_ref(&a));
    assert_eq!(desk.input().picture("files"), None);
    // The next files join the first one.
    copy_files(&mut desk, std::slice::from_ref(&b));
    desk.press("cmd-v");
    assert_eq!(desk.input().paths("files"), [a.clone(), b]);

    copy_picture(&mut desk);
    desk.press("cmd-v");
    assert!(desk.input().picture("files").is_some());
    assert!(desk.input().paths("files").is_empty());
    desk.drop_on("files-field", std::slice::from_ref(&a));
    assert_eq!(desk.input().paths("files"), [a]);
    assert_eq!(desk.events(), [FormEvent::Changed; 5]);
    assert_eq!(desk.notices(), 0);
}

#[gpui_kit::test]
fn the_user_removes_a_pasted_image(cx: &mut TestAppContext) {
    let mut desk = Desk::new(images, cx);
    copy_picture(&mut desk);
    for remove in ["files-remove-0", "files-clear"] {
        desk.click("files-paste");
        assert!(!desk.input().is_empty("files"));
        desk.click(remove);
        assert!(desk.input().is_empty("files"));
        assert!(!desk.has("files-path-0"));
    }
    desk.click("files-paste");
    desk.press("down");
    desk.press("delete");
    assert!(desk.input().is_empty("files"));
}

#[gpui_kit::test]
fn a_clipboard_without_a_file_has_a_reason(cx: &mut TestAppContext) {
    let mut desk = Desk::new(files, cx);
    assert!(!desk.has("files-paste"), "the field takes only files");
    desk.focus("files");
    copy_picture(&mut desk);
    desk.press("cmd-v");
    assert!(desk.input().is_empty("files"));
    assert_eq!(desk.notices(), 1);

    let mut desk = Desk::new(images, desk.cx);
    let text = ClipboardItem::new_string("text".to_owned());
    desk.act(|_, cx| cx.write_to_clipboard(text));
    desk.click("files-paste");
    assert!(desk.input().is_empty("files"));
    assert_eq!(desk.notices(), 1);
    assert_eq!(desk.events(), []);
}
