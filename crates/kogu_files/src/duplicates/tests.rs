use std::{
    collections::HashMap,
    fs,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use kogu_tool::{Control, Files, Input, Part, Problem, Report, Tool as _, testing};
use tempfile::TempDir;

use super::{Duplicates, search::Places};

/// The tool without protected places, because the folder for temporary files is in one.
const TOOL: Duplicates = Duplicates {
    places: Places {
        protected: Vec::new(),
        documents: Vec::new(),
    },
};

/// Creates a folder with a path without symbolic links and without a dot in a name.
fn folder() -> (TempDir, PathBuf) {
    let folder = tempfile::Builder::new().prefix("kogu").tempdir().unwrap();
    let path = fs::canonicalize(folder.path()).unwrap();
    (folder, path)
}

fn write(path: &Path, content: &[u8], days: u64) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
    let time = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000 + days * 86_400);
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(time)
        .unwrap();
}

fn input(root: &Path) -> Input {
    let input = Input::new("").with("source", vec![root.to_path_buf()]);
    testing::complete(&TOOL, input)
}

fn run(input: Input) -> Report {
    testing::run(&TOOL, input).unwrap()
}

fn files(report: &Report) -> &Files {
    let files = report.parts.iter().find_map(|part| match part {
        Part::Files(files) => Some(files),
        _ => None,
    });
    files.unwrap()
}

/// Returns the files of each group, with a star for a selected file.
fn groups(report: &Report, root: &Path) -> Vec<Vec<String>> {
    let groups = files(report).groups.iter().map(|group| {
        let files = group.files.iter().map(|file| {
            let star = if file.is_selected { "*" } else { "" };
            let path = file.path.strip_prefix(root).unwrap().display();
            format!("{star}{path}")
        });
        files.collect()
    });
    groups.collect()
}

fn first_note(report: &Report) -> &str {
    match &report.parts[0] {
        Part::Note(note) => &note.text,
        part => panic!("{part:?}"),
    }
}

fn check(root: &Path, paths: &[&str]) -> Result<HashMap<PathBuf, PathBuf>, Problem> {
    let paths: Vec<_> = paths.iter().map(|path| root.join(path)).collect();
    TOOL.check_removal(&input(root), &paths, &Control::default())
}

#[test]
fn files_with_the_same_content_are_a_group() {
    let (_folder, root) = folder();
    let mut content = vec![7; 50_000];
    write(&root.join("new/copy.bin"), &content, 2);
    write(&root.join("old/original.bin"), &content, 1);
    write(&root.join("newest.bin"), &content, 3);
    // The file has the same size and the same start, but another end.
    content[49_999] = 8;
    write(&root.join("other.bin"), &content, 1);
    write(&root.join("small a"), &[1; 2000], 1);
    write(&root.join("small b"), &[1; 2000], 2);
    let report = run(input(&root));
    assert_eq!(
        groups(&report, &root),
        [
            vec!["old/original.bin", "*new/copy.bin", "*newest.bin"],
            vec!["small a", "*small b"],
        ]
    );
    assert_eq!(files(&report).groups[0].title, "3 copies");
    assert_eq!(files(&report).groups[0].detail, "50.0 KB each");
    assert!(first_note(&report).starts_with("3 files are copies"));
}

#[test]
fn the_choice_decides_which_file_stays() {
    let (_folder, root) = folder();
    write(&root.join("a/long name"), &[1; 5000], 1);
    write(&root.join("a/b/new"), &[1; 5000], 9);
    write(&root.join("x"), &[1; 5000], 5);
    let kept = |id| {
        let report = run(input(&root).with_choice("keeps", id));
        groups(&report, &root)[0][0].clone()
    };
    assert_eq!(kept("oldest"), "a/long name");
    assert_eq!(kept("newest"), "a/b/new");
    assert_eq!(kept("shortest"), "x");
}

#[test]
fn empty_files_links_and_packages_are_no_duplicates() {
    let (_folder, root) = folder();
    write(&root.join("file"), &[1; 5000], 1);
    fs::hard_link(root.join("file"), root.join("hard link")).unwrap();
    symlink(root.join("file"), root.join("symbolic link")).unwrap();
    write(&root.join("Notes.app/Contents/file"), &[1; 5000], 1);
    write(&root.join("My.photoslibrary/file"), &[1; 5000], 1);
    write(&root.join("project/.git/file"), &[1; 5000], 1);
    write(&root.join(".hidden"), &[1; 5000], 1);
    write(&root.join("empty a"), &[], 1);
    write(&root.join("empty b"), &[], 1);
    write(&root.join("tiny a"), &[1; 999], 1);
    write(&root.join("tiny b"), &[1; 999], 1);
    let report = run(input(&root));
    assert_eq!(
        first_note(&report),
        "Kogu found no files with the same content."
    );
    let report = run(input(&root)
        .with("includes_hidden", true)
        .with("minimum", 0));
    // The hard link has the same identity as the file, so one of both names is present.
    let groups = groups(&report, &root);
    assert_eq!(groups.len(), 2, "{groups:?}");
    assert_eq!(groups[0].len(), 2, "{groups:?}");
    assert!(groups[0].iter().any(|file| file.ends_with(".hidden")));
    assert_eq!(groups[1], ["tiny a", "*tiny b"]);
}

#[test]
fn a_file_with_several_names_is_not_selected() {
    let (_folder, root) = folder();
    write(&root.join("a"), &[1; 5000], 1);
    write(&root.join("b"), &[1; 5000], 2);
    let (_other, outside) = folder();
    fs::hard_link(root.join("b"), outside.join("b")).unwrap();
    let report = run(input(&root));
    assert_eq!(groups(&report, &root), [["a", "b"]]);
    assert!(files(&report).groups[0].files[1].detail.contains("2 names"));
}

#[test]
fn overlapping_folders_count_once() {
    let (_folder, root) = folder();
    write(&root.join("a/file"), &[1; 5000], 1);
    let roots = vec![root.join("a"), root.clone(), root.join("a")];
    let report = run(input(&root).with("source", roots));
    assert_eq!(
        first_note(&report),
        "Kogu found no files with the same content."
    );
}

#[test]
fn a_folder_inside_a_package_is_a_problem() {
    let (_folder, root) = folder();
    for name in ["Notes.app/Contents", ".git/objects"] {
        fs::create_dir_all(root.join(name)).unwrap();
        let problem = testing::run(&TOOL, input(&root.join(name))).unwrap_err();
        assert!(problem.message.contains("belongs to"), "{problem:?}");
    }
}

#[test]
fn a_copy_can_go_if_an_equal_file_stays() {
    let (_folder, root) = folder();
    for name in ["a", "b", "c"] {
        write(&root.join(name), &[1; 50_000], 1);
    }
    // The result has a file that stays for each file.
    let copies = check(&root, &["a", "c"]).unwrap();
    let pair = |name: &str| (root.join(name), root.join("b"));
    assert_eq!(copies, HashMap::from([pair("a"), pair("c")]));
    assert_eq!(check(&root, &["b"]).unwrap().len(), 1);
    assert!(check(&root, &[]).unwrap().is_empty());
}

#[test]
fn the_last_copy_must_stay() {
    let (_folder, root) = folder();
    write(&root.join("a"), &[1; 5000], 1);
    write(&root.join("b"), &[1; 5000], 1);
    let problem = check(&root, &["a", "b"]).unwrap_err();
    assert_eq!(
        problem.message,
        format!("No copy of {} stays.", root.join("a").display())
    );
    // A further name of a selected file is not a copy.
    fs::hard_link(root.join("a"), root.join("c")).unwrap();
    assert!(check(&root, &["a", "b"]).is_err());
    assert!(check(&root, &["a"]).is_ok());
    // One wrong group stops the complete selection.
    write(&root.join("d"), &[2; 5000], 1);
    write(&root.join("e"), &[2; 5000], 1);
    assert!(check(&root, &["a", "b", "d"]).is_err());
}

#[test]
fn a_file_that_changed_after_the_search_must_stay() {
    let (_folder, root) = folder();
    write(&root.join("a"), &[1; 50_000], 1);
    write(&root.join("b"), &[1; 50_000], 1);
    let report = run(input(&root));
    assert_eq!(groups(&report, &root), [["a", "*b"]]);
    // The size and the time stay, so only the complete comparison finds the change.
    let mut changed = vec![1; 50_000];
    changed[40_000] = 2;
    write(&root.join("a"), &changed, 1);
    let problem = check(&root, &["b"]).unwrap_err();
    assert!(problem.message.contains("No copy of"), "{problem:?}");
    fs::remove_file(root.join("a")).unwrap();
    assert!(check(&root, &["b"]).is_err());
    fs::remove_file(root.join("b")).unwrap();
    let problem = check(&root, &["b"]).unwrap_err();
    assert_eq!(problem.message, "b does not exist.");
}

#[test]
fn a_file_outside_the_search_must_stay() {
    let (_folder, root) = folder();
    let (_other, outside) = folder();
    write(&root.join("a"), &[1; 5000], 1);
    write(&root.join("Notes.app/a"), &[1; 5000], 1);
    write(&outside.join("a"), &[1; 5000], 1);
    symlink(root.join("a"), root.join("link")).unwrap();
    assert!(check(&root, &["Notes.app/a"]).is_err());
    assert!(check(&root, &["link"]).is_err());
    assert!(check(&root, &[outside.join("a").to_str().unwrap()]).is_err());
    // A copy outside the chosen folders does not count as a copy that stays.
    assert!(check(&root, &["a"]).is_err());
}

#[test]
fn a_canceled_check_is_not_a_permission() {
    let (_folder, root) = folder();
    write(&root.join("a"), &[1; 5000], 1);
    write(&root.join("b"), &[1; 5000], 1);
    let control = Control::default();
    control.cancel();
    let result = TOOL.check_removal(&input(&root), &[root.join("b")], &control);
    assert!(result.unwrap_err().is_canceled());
    assert!(TOOL.run(&input(&root), &control).unwrap_err().is_canceled());
}

#[test]
fn the_packages_of_macos_stay_closed() {
    let (_folder, root) = folder();
    write(&root.join("file"), &[1; 5000], 1);
    // Only macOS knows the type of the first name. The list also covers the types
    // of apps that are not on the Mac.
    let packages = [
        "Standard.osax",
        "Old.photolibrary",
        "Film.theater",
        "Novel.scriv",
        "Book.epub",
    ];
    for package in packages {
        write(&root.join(package).join("file"), &[1; 5000], 2);
        let problem = testing::run(&TOOL, input(&root.join(package))).unwrap_err();
        assert!(problem.message.contains("belongs to"), "{problem:?}");
        assert!(check(&root, &[&format!("{package}/file")]).is_err());
    }
    let report = run(input(&root));
    assert_eq!(
        first_note(&report),
        "Kogu found no files with the same content."
    );
    // A dot alone makes no package.
    write(&root.join("node.js/file"), &[1; 5000], 2);
    assert_eq!(
        groups(&run(input(&root)), &root),
        [["file", "*node.js/file"]]
    );
}

#[test]
fn a_file_in_a_repository_is_not_selected() {
    let (_folder, root) = folder();
    write(&root.join("a/LICENSE"), &[1; 5000], 1);
    write(&root.join("project/one/LICENSE"), &[1; 5000], 2);
    write(&root.join("module/LICENSE"), &[1; 5000], 3);
    write(&root.join("bare.git/objects/LICENSE"), &[1; 5000], 4);
    write(&root.join("z/LICENSE"), &[1; 5000], 5);
    fs::create_dir(root.join("project/.git")).unwrap();
    // A submodule has a file with the place of its data.
    fs::write(root.join("module/.git"), "gitdir: ../data").unwrap();
    // `git init --bare` creates the entries.
    fs::create_dir(root.join("bare.git/refs")).unwrap();
    fs::write(root.join("bare.git/HEAD"), "ref: refs/heads/main").unwrap();
    let report = run(input(&root));
    assert_eq!(
        groups(&report, &root),
        [[
            "a/LICENSE",
            "project/one/LICENSE",
            "module/LICENSE",
            "bare.git/objects/LICENSE",
            "*z/LICENSE"
        ]]
    );
    let detail = &files(&report).groups[0].files[1].detail;
    assert!(detail.ends_with(", in a Git repository"), "{detail}");
    // The folder of the search can be inside the repository.
    write(&root.join("project/one/copy"), &[1; 5000], 9);
    let inside = root.join("project/one");
    assert_eq!(groups(&run(input(&inside)), &inside), [["LICENSE", "copy"]]);
    // The user can select a file.
    assert!(check(&root, &["project/one/LICENSE"]).is_ok());
}

#[test]
fn a_file_in_a_protected_place_is_not_selected() {
    let (_folder, root) = folder();
    for (name, day) in [("a", 1), ("Library/b", 2), (".config/c", 3), ("d", 4)] {
        write(&root.join(name), &[1; 5000], day);
    }
    let tool = Duplicates {
        places: Places {
            protected: vec![root.join("Library")],
            documents: Vec::new(),
        },
    };
    let result = |folder: &Path| {
        let input = input(folder).with("includes_hidden", true);
        groups(&testing::run(&tool, input).unwrap(), &root)
    };
    assert_eq!(result(&root), [["a", "Library/b", ".config/c", "*d"]]);
    write(&root.join("Library/x/e"), &[1; 5000], 5);
    assert_eq!(
        result(&root.join("Library")),
        [["Library/b", "Library/x/e"]]
    );
    write(&root.join(".config/x/f"), &[1; 5000], 6);
    assert_eq!(
        result(&root.join(".config")),
        [[".config/c", ".config/x/f"]]
    );
}

#[test]
fn a_document_in_the_cloud_is_selected() {
    let (_folder, root) = folder();
    let cloud = root.join("Library/Mobile Documents");
    for (name, day) in [("a", 1), ("Library/b", 2)] {
        write(&root.join(name), &[1; 5000], day);
    }
    for (name, day) in [("Drive/c", 3), ("Drive/.hidden/d", 4), ("project/e", 5)] {
        write(&cloud.join(name), &[1; 5000], day);
    }
    fs::create_dir(cloud.join("project/.git")).unwrap();
    let tool = Duplicates {
        places: Places {
            protected: vec![root.join("Library")],
            documents: vec![cloud.clone()],
        },
    };
    let result = |folder: &Path| {
        let input = input(folder).with("includes_hidden", true);
        let report = testing::run(&tool, input).unwrap();
        groups(&report, &root).concat()
    };
    let (hidden, repository) = (
        "Library/Mobile Documents/Drive/.hidden/d",
        "Library/Mobile Documents/project/e",
    );
    let drive = "*Library/Mobile Documents/Drive/c";
    assert_eq!(result(&root), ["a", "Library/b", drive, hidden, repository]);
    write(&cloud.join("Drive/x/f"), &[1; 5000], 6);
    let last = "*Library/Mobile Documents/Drive/x/f";
    assert_eq!(result(&cloud.join("Drive")), [&drive[1..], hidden, last]);
    // The home folder can be a repository.
    fs::create_dir(root.join(".git")).unwrap();
    for folder in [&root, &root.join("Library"), &cloud] {
        let files = result(folder);
        assert!(files.iter().all(|file| !file.starts_with('*')), "{files:?}");
    }
}

#[test]
fn the_places_of_macos_are_protected() {
    let Places {
        protected: places,
        documents,
    } = Duplicates::default().places;
    for place in [
        "/Applications",
        "/Library",
        "/System",
        "/opt",
        "/usr",
        "/private",
    ] {
        assert!(places.contains(&PathBuf::from(place)), "{place}");
    }
    let home = fs::canonicalize(std::env::home_dir().unwrap()).unwrap();
    assert!(places.contains(&home.join("Library")));
    assert!(places.contains(&home.join("Applications")));
    // `FileManager.url(forUbiquityContainerIdentifier:)` returns a folder in the first one.
    // `NSFileProviderManager` uses the second one.
    assert_eq!(
        documents,
        ["Mobile Documents", "CloudStorage"].map(|name| home.join("Library").join(name))
    );
}
