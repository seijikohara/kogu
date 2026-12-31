use std::{
    fs,
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
};

use kogu_tool::Control;
use tempfile::TempDir;

use super::{ignores, snapshot::Snapshot};

struct Place {
    _folder: TempDir,
    root: PathBuf,
    snapshot: Snapshot,
}

impl Place {
    /// Creates a folder with files, and takes a snapshot.
    fn new(files: &[&str], patterns: &str) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(folder.path()).unwrap();
        for file in files {
            fs::create_dir_all(root.join(file).parent().unwrap()).unwrap();
            fs::write(root.join(file), file).unwrap();
        }
        let ignores = ignores(patterns).unwrap();
        let snapshot = Snapshot::new(&root, ignores, &Control::default()).unwrap();
        Self {
            _folder: folder,
            root,
            snapshot,
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    /// Returns the changes of the paths as texts.
    fn settle(&mut self, names: &[&str]) -> Vec<String> {
        let paths = names.iter().map(|name| self.root.join(name)).collect();
        let changes = self.snapshot.settle(paths);
        changes
            .iter()
            .map(|change| change.title(&self.root))
            .collect()
    }
}

#[test]
fn a_new_a_changed_and_a_removed_file_are_changes() {
    let mut place = Place::new(&["a", "b", "same"], "");
    fs::write(place.path("new"), "1").unwrap();
    fs::write(place.path("a"), "longer").unwrap();
    fs::remove_file(place.path("b")).unwrap();
    let changes = place.settle(&["new", "a", "b", "same", "unknown"]);
    assert_eq!(changes, ["Changed a", "Created new", "Deleted b"]);
    assert_eq!(place.settle(&["new", "a", "b"]), Vec::<String>::new());
}

#[test]
fn new_permissions_are_no_change_of_the_content() {
    let mut place = Place::new(&["a"], "");
    fs::set_permissions(place.path("a"), fs::Permissions::from_mode(0o600)).unwrap();
    xattr::set(place.path("a"), "com.example.note", b"value").unwrap();
    assert_eq!(place.settle(&["a"]), Vec::<String>::new());
}

#[test]
fn a_moved_file_is_one_change_with_both_names() {
    let mut place = Place::new(&["a", "folder/b"], "");
    fs::rename(place.path("a"), place.path("folder/c")).unwrap();
    let changes = place.settle(&["a", "folder/c", "folder"]);
    assert_eq!(changes, ["Renamed a to folder/c"]);
}

#[test]
fn a_moved_folder_moves_its_content() {
    let mut place = Place::new(&["old/x/1", "old/2", "old2"], "");
    fs::rename(place.path("old"), place.path("new")).unwrap();
    assert_eq!(place.settle(&["old", "new"]), ["Renamed old to new"]);
    // The files inside are known with their new path.
    fs::remove_file(place.path("new/x/1")).unwrap();
    assert_eq!(place.settle(&["new/x/1"]), ["Deleted new/x/1"]);
    fs::write(place.path("old2"), "changed").unwrap();
    assert_eq!(place.settle(&["old2"]), ["Changed old2"]);
}

#[test]
fn a_new_folder_reports_its_content() {
    let mut place = Place::new(&["moved"], "");
    fs::create_dir_all(place.path("new/x")).unwrap();
    fs::write(place.path("new/x/1"), "1").unwrap();
    fs::rename(place.path("moved"), place.path("new/moved")).unwrap();
    let changes = place.settle(&["new", "new/x/1", "moved"]);
    assert_eq!(
        changes,
        [
            "Created new",
            "Created new/x",
            "Created new/x/1",
            "Renamed moved to new/moved"
        ]
    );
    fs::remove_dir_all(place.path("new/x")).unwrap();
    // A removed folder is one change.
    assert_eq!(place.settle(&["new/x", "new/x/1"]), ["Deleted new/x"]);
}

#[test]
fn an_editor_that_replaces_a_file_changes_it() {
    let mut place = Place::new(&["a"], "");
    fs::write(place.path("a.new"), "new").unwrap();
    fs::rename(place.path("a.new"), place.path("a")).unwrap();
    assert_eq!(place.settle(&["a", "a.new"]), ["Changed a"]);
}

#[test]
fn a_change_of_the_case_is_a_new_name() {
    let mut place = Place::new(&["name"], "");
    fs::rename(place.path("name"), place.path("Name")).unwrap();
    assert_eq!(place.settle(&["name", "Name"]), ["Renamed name to Name"]);
    assert_eq!(place.settle(&["name", "Name"]), Vec::<String>::new());
}

#[test]
fn a_change_to_lowercase_is_a_new_name() {
    let mut place = Place::new(&["Name"], "");
    fs::rename(place.path("Name"), place.path("name")).unwrap();
    assert_eq!(place.settle(&["name", "Name"]), ["Renamed Name to name"]);
    assert_eq!(place.settle(&["Name"]), Vec::<String>::new());
}

#[test]
fn each_name_of_a_file_is_a_file() {
    let mut place = Place::new(&["a"], "");
    fs::hard_link(place.path("a"), place.path("b")).unwrap();
    assert_eq!(place.settle(&["b"]), ["Created b"]);
    fs::remove_file(place.path("a")).unwrap();
    fs::remove_file(place.path("b")).unwrap();
    assert_eq!(place.settle(&["a", "b"]), ["Deleted a", "Deleted b"]);
}

#[test]
fn an_ignored_name_has_no_changes() {
    let mut place = Place::new(&["a"], "*.tmp, .git ,");
    fs::create_dir_all(place.path(".git/objects")).unwrap();
    fs::create_dir_all(place.path("x/y.tmp")).unwrap();
    for file in ["b.tmp", ".git/objects/1", "x/y.tmp/z", "b.tmp2"] {
        fs::write(place.path(file), "1").unwrap();
    }
    let changes = place.settle(&[
        "b.tmp",
        ".git/objects/1",
        ".git",
        "x",
        "x/y.tmp/z",
        "b.tmp2",
    ]);
    assert_eq!(changes, ["Created b.tmp2", "Created x"]);
    assert!(ignores("[").is_err());
}

#[test]
fn a_complete_check_finds_lost_changes() {
    let mut place = Place::new(&["a", "b"], "");
    fs::remove_file(place.path("a")).unwrap();
    fs::create_dir(place.path("x")).unwrap();
    fs::write(place.path("x/new"), "1").unwrap();
    let changes = place.snapshot.settle_all(&Control::default()).unwrap();
    let titles: Vec<_> = changes
        .iter()
        .map(|change| change.title(&place.root))
        .collect();
    assert_eq!(titles, ["Created x", "Created x/new", "Deleted a"]);
    assert!(place.snapshot.has_root());
    fs::remove_dir_all(&place.root).unwrap();
    assert!(!place.snapshot.has_root());
    let _: &Path = &place.root;
}
