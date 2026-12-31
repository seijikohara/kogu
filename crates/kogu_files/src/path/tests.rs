use std::{fs, path::PathBuf};

use kogu_tool::{Clip, Confidence, Input, Part, Report, Table, Tool as _, testing};

use super::PathTool;

fn tool() -> PathTool {
    PathTool {
        home: Some(PathBuf::from("/Users/ada")),
    }
}

fn run(source: &str, base: &str) -> Report {
    let input = Input::new("").with("source", source).with("base", base);
    testing::run(&tool(), input).unwrap()
}

fn table(report: &Report) -> &Table {
    let table = report.parts.iter().find_map(|part| match part {
        Part::Table(table) => Some(table),
        _ => None,
    });
    table.unwrap()
}

#[track_caller]
fn check(source: &str, facts: &[(&str, &str)]) {
    let report = run(source, "");
    for (name, value) in facts {
        assert_eq!(report.fact(name), Some(*value), "{source}: {name}");
    }
}

#[test]
fn a_path_has_parts() {
    // `python3 -c "import posixpath as p; ..."` gives the parts and the short form.
    check(
        "/Users/ada//Work/../notes/a.tar.gz",
        &[
            ("Folder", "/Users/ada/notes"),
            ("Name", "a.tar.gz"),
            ("Extension", "gz"),
            ("Short form", "/Users/ada/notes/a.tar.gz"),
            ("With the home folder", "~/notes/a.tar.gz"),
        ],
    );
    check("/Users/ada/.zshrc", &[("Name", ".zshrc")]);
    assert_eq!(run("/Users/ada/.zshrc", "").fact("Extension"), None);
    check("/..", &[("Short form", "/")]);
    check(
        "/a/b/",
        &[("Short form", "/a/b"), ("Name", "b"), ("Folder", "/a")],
    );
    check(
        "a/./b/../../../c",
        &[("Short form", "../c"), ("Folder", "..")],
    );
    check("a/..", &[("Short form", ".")]);
    let root = run("/", "");
    assert_eq!(root.fact("Name"), None);
    assert_eq!(root.fact("Short form"), Some("/"));
}

#[test]
fn a_path_in_the_home_folder_is_complete() {
    check(
        "~/Documents/My File.txt",
        &[
            ("Short form", "/Users/ada/Documents/My File.txt"),
            ("With the home folder", "~/Documents/My File.txt"),
            ("For the shell", "~/'Documents/My File.txt'"),
        ],
    );
    check("~", &[("Short form", "/Users/ada"), ("For the shell", "~")]);
    let report = run("/Users/adam/a", "");
    assert_eq!(report.fact("With the home folder"), None);
}

#[test]
fn a_relative_form_needs_a_base() {
    // `python3 -c "import posixpath as p; print(p.relpath('/a/b/c', '/a/d/e'))"`.
    assert_eq!(
        run("/a/b/c", "/a/d/e").fact("Relative form"),
        Some("../../b/c")
    );
    assert_eq!(run("/a/b", "/a/b/").fact("Relative form"), Some("."));
    assert_eq!(run("/a", "").fact("Relative form"), None);
    assert_eq!(run("~/a", "/Users/ada").fact("Relative form"), Some("a"));
    // A relative path starts in the base.
    let report = run("../c", "/a/b");
    assert_eq!(report.fact("Complete path"), Some("/a/c"));
    assert_eq!(report.fact("Relative form"), Some("../c"));
    let report = run(r"C:\Users\Ada\a.txt", r"c:\users\Bob");
    assert_eq!(report.fact("Relative form"), Some(r"..\Ada\a.txt"));
    assert_eq!(run(r"D:\a", r"C:\a").fact("Relative form"), None);
}

#[test]
fn a_path_has_a_safe_form_for_the_shell() {
    // `python3 -c "import shlex; print(shlex.quote(...))"` gives the forms.
    check("/a/b-c_1.txt", &[("For the shell", "/a/b-c_1.txt")]);
    check(
        "/a/it's $HOME",
        &[("For the shell", r#"'/a/it'"'"'s $HOME'"#)],
    );
    check("/a/値", &[("For the shell", "'/a/値'")]);
    check(r"C:\My Files\a", &[("For PowerShell", r"'C:\My Files\a'")]);
    check(r"C:\it's", &[("For PowerShell", r"'C:\it''s'")]);
}

#[test]
fn a_path_has_a_url() {
    // `python3 -c "import pathlib; print(pathlib.PurePosixPath('...').as_uri())"`.
    check(
        "/a b/値#1%.txt",
        &[("File URL", "file:///a%20b/%E5%80%A4%231%25.txt")],
    );
    check(r"C:\a b\c", &[("File URL", "file:///C:/a%20b/c")]);
    check(
        r"\\server\share\a",
        &[("File URL", "file://server/share/a")],
    );
    check(
        "file:///a%20b/%E5%80%A4%231%25.txt",
        &[("Short form", "/a b/値#1%.txt"), ("Extension", "txt")],
    );
    check("file://localhost/a", &[("Short form", "/a")]);
    check("file:///C:/a%20b", &[("Short form", r"C:\a b")]);
    check(
        "file://server/share/a",
        &[("Short form", r"\\server\share\a")],
    );
    assert_eq!(run("a/b", "").fact("File URL"), None);
}

#[test]
fn a_path_has_a_form_for_windows_and_for_wsl() {
    check(
        r"c:\Users/Ada\.\x\..\a.TXT",
        &[
            ("Short form", r"C:\Users\Ada\a.TXT"),
            ("Folder", r"C:\Users\Ada"),
            ("Name", "a.TXT"),
            ("Extension", "TXT"),
            ("For WSL", "/mnt/c/Users/Ada/a.TXT"),
        ],
    );
    check(r"C:\", &[("Short form", r"C:\"), ("For WSL", "/mnt/c")]);
    check(r"C:\..\a", &[("Short form", r"C:\a")]);
    check("/mnt/d/a/b", &[("For Windows", r"D:\a\b")]);
    check("/mnt/d", &[("For Windows", r"D:\")]);
    assert_eq!(
        run("/mnt/data/a", "").fact("For Windows"),
        Some(r"\mnt\data\a")
    );
    assert_eq!(run(r"\\server\share\a", "").fact("For WSL"), None);
}

#[test]
fn a_copied_path_can_have_quotes_and_escapes() {
    check("'/a b/c'", &[("Short form", "/a b/c")]);
    check(r#""C:\a b\c""#, &[("Short form", r"C:\a b\c")]);
    check(r"/a\ b/\(c\)", &[("Short form", "/a b/(c)")]);
    check("'", &[("Short form", "'")]);
}

#[test]
fn an_existing_file_has_a_type_and_a_size() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.txt");
    fs::write(&path, "four").unwrap();
    let report = run(path.to_str().unwrap(), "");
    assert_eq!(report.fact("On the disk"), Some("File, 4 bytes"));
    let report = run(folder.path().to_str().unwrap(), "");
    assert_eq!(report.fact("On the disk"), Some("Folder"));
    let report = run("/missing/file", "");
    assert_eq!(report.fact("On the disk"), Some("Does not exist"));
    assert_eq!(run("a/b", "").fact("On the disk"), None);
}

#[test]
fn several_paths_are_a_table() {
    let report = run("/a/b.txt\r\n\n~/c\n", "/a");
    let table = table(&report);
    assert_eq!(table.rows.len(), 2);
    let titles: Vec<_> = table
        .columns
        .iter()
        .map(|column| column.title.as_str())
        .collect();
    assert_eq!(titles[..4], ["Path", "Folder", "Name", "Extension"]);
    let row: Vec<_> = table.rows[1]
        .iter()
        .map(|cell| cell.text.as_str())
        .collect();
    assert_eq!(row[..3], ["/Users/ada/c", "/Users/ada", "c"]);
    let place = titles.iter().position(|title| *title == "Relative form");
    assert_eq!(row[place.unwrap()], "../Users/ada/c");
    assert!(testing::run(&tool(), Input::new("").with("source", " \n")).is_err());
}

#[test]
fn a_path_is_recognized_by_its_start() {
    let confidence = |text: &str| {
        let recognition = tool().recognize(Clip::Text(text));
        recognition.map(|recognition| recognition.confidence)
    };
    assert_eq!(confidence("/Users/ada"), Some(Confidence::Possible));
    assert_eq!(confidence("~/a"), Some(Confidence::Possible));
    assert_eq!(confidence(r"C:\a"), Some(Confidence::Possible));
    assert_eq!(confidence("file:///a"), Some(Confidence::Likely));
    for text in [
        "/",
        "//",
        "// comment",
        "/a\n/b",
        "a/b",
        "C:",
        "~",
        "/* a */",
        "/>",
    ] {
        assert_eq!(confidence(text), None, "{text}");
    }
    assert_eq!(confidence(&"/a".repeat(1_000_000)), None);
}
