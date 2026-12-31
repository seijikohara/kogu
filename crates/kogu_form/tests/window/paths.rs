//! The lists of files and folders.

use std::fs;

use kogu_tool::Wants;

use super::*;

fn files(_: &Input) -> Vec<Field> {
    vec![Field::paths("files", "Files", Wants::Files)]
}

fn folder(_: &Input) -> Vec<Field> {
    vec![Field::paths("folder", "Folder", Wants::Folder)]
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
