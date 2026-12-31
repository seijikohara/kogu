use std::{
    fs,
    os::unix::fs::{PermissionsExt as _, symlink},
    path::{Path, PathBuf},
    process::Command,
};

use kogu_tool::{Clip, Input, Part, Report, Table, Tone, Tool as _, testing};
use tempfile::TempDir;

use super::FileInspector;

fn file(name: &str, content: &[u8]) -> (TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let path = fs::canonicalize(folder.path()).unwrap().join(name);
    fs::write(&path, content).unwrap();
    (folder, path)
}

fn run(path: &Path) -> Report {
    let input = Input::new("").with("source", vec![path.to_path_buf()]);
    testing::run(&FileInspector, input).unwrap()
}

fn cautions(report: &Report) -> Vec<&str> {
    let notes = report.parts.iter().filter_map(|part| match part {
        Part::Note(note) if note.tone == Tone::Caution => Some(note.text.as_str()),
        _ => None,
    });
    notes.collect()
}

fn table(report: &Report) -> Option<&Table> {
    report.parts.iter().find_map(|part| match part {
        Part::Table(table) => Some(table),
        _ => None,
    })
}

/// The start of a PNG file with 3 × 2 pixels. The PNG specification defines the bytes.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x03\0\0\0\x02\x08\x02\0\0\0";

#[test]
fn an_image_has_a_type_and_a_size() {
    let (_folder, path) = file("a.png", PNG);
    let report = run(&path);
    assert_eq!(report.fact("Type"), Some("PNG image"));
    assert_eq!(report.fact("Pixels"), Some("3 × 2"));
    assert_eq!(report.fact("Size"), Some("29 bytes"));
    assert_eq!(cautions(&report), Vec::<&str>::new());
}

#[test]
fn a_wrong_extension_is_a_caution() {
    let (_folder, path) = file("a.JPG", PNG);
    assert_eq!(
        cautions(&run(&path)),
        ["The type of the content is PNG image, but the extension is .JPG."]
    );
    let (_folder, path) = file("a.png", b"plain text");
    assert_eq!(
        cautions(&run(&path)),
        ["The type of the content is Text, but the extension is .png."]
    );
    for (name, content) in [
        ("a", PNG),
        ("a.unknown", PNG),
        ("a.csv", b"a,b".as_slice()),
        ("a.docx", b"PK\x03\x04"),
        ("empty.png", b""),
    ] {
        let (_folder, path) = file(name, content);
        assert_eq!(cautions(&run(&path)), Vec::<&str>::new(), "{name}");
    }
}

#[test]
fn a_text_has_an_encoding_and_line_ends() {
    // `iconv -t SHIFT_JIS` and `iconv -t UTF-16LE` give the bytes.
    let shift_jis = b"\x93\xfa\x96\x7b\x8c\xea\x82\xcc\x95\xb6\x8f\xcd\x82\xc5\x82\xb7\x81\x42\n";
    let cases: [(&[u8], &str, &str); 7] = [
        (b"a\nb\n", "ASCII", "LF (macOS, Linux)"),
        ("値\r\nb\r\n".as_bytes(), "UTF-8", "CRLF (Windows)"),
        (b"\xef\xbb\xbfa\rb", "UTF-8 with BOM", "CR (old Mac)"),
        (b"\xff\xfea\0\n\0", "UTF-16LE with BOM", "LF (macOS, Linux)"),
        (shift_jis, "Shift_JIS", "LF (macOS, Linux)"),
        (b"a\nb\r\nc", "ASCII", "Mixed: 1 LF, 1 CRLF"),
        (b"one line", "ASCII", "One line"),
    ];
    for (content, encoding, ends) in cases {
        let (_folder, path) = file("a.txt", content);
        let report = run(&path);
        assert_eq!(report.fact("Type"), Some("Text"), "{encoding}");
        assert_eq!(report.fact("Text encoding"), Some(encoding));
        assert_eq!(report.fact("Line ends"), Some(ends));
        assert_eq!(report.first_text(), "", "a text needs no list of strings");
    }
    // The sample ends inside a character.
    let (_folder, path) = file("long.txt", format!("a{}", "値".repeat(400_000)).as_bytes());
    assert_eq!(run(&path).fact("Text encoding"), Some("UTF-8"));
}

#[test]
fn binary_data_has_strings() {
    let content = b"\0\x01name\0abc\0longer text\xff\xfe\0\xe5\x80\xa4\xe5\x80\xa4\xe5\x80\xa4\xe5\x80\xa4\0end!";
    let (_folder, path) = file("a.bin", content);
    let report = run(&path);
    assert_eq!(report.fact("Type"), Some("Binary data"));
    assert_eq!(report.first_text(), "name\nlonger text\n値値値値\nend!");
    let (_folder, path) = file("many.bin", &b"text\0".repeat(3000));
    let report = run(&path);
    assert_eq!(report.first_text().lines().count(), 2000);
}

#[test]
fn the_information_about_the_file_is_complete() {
    let (_folder, path) = file("a.txt", b"text");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o4754)).unwrap();
    fs::hard_link(&path, path.with_file_name("b")).unwrap();
    let report = run(&path);
    // `ls -l` shows the same permissions.
    assert_eq!(report.fact("Permissions"), Some("rwsr-xr--"));
    let user = Command::new("/usr/bin/id").arg("-un").output().unwrap();
    let user = String::from_utf8(user.stdout).unwrap();
    assert_eq!(report.fact("Owner"), Some(user.trim()));
    assert_eq!(report.fact("Names"), Some("2"));
    assert!(report.fact("Changed").is_some() && report.fact("Created").is_some());
    let link = path.with_file_name("link");
    symlink(&path, &link).unwrap();
    assert_eq!(run(&link).fact("Link to"), path.to_str());
}

#[test]
fn a_download_has_an_origin() {
    let (_folder, path) = file("a.txt", b"text");
    // `68e7780c` is the time in seconds as a hexadecimal number.
    let mark = b"0083;68e7780c;Safari;01234567-89AB-CDEF-0123-456789ABCDEF";
    xattr::set(&path, "com.apple.quarantine", mark).unwrap();
    // `plutil -convert binary1` made the list from two invented URLs.
    let list = tempfile::NamedTempFile::new().unwrap();
    let xml = "<plist version=\"1.0\"><array><string>https://example.com/a.txt</string>\
        <string>https://example.com/</string></array></plist>";
    fs::write(list.path(), xml).unwrap();
    let status = Command::new("/usr/bin/plutil")
        .args(["-convert", "binary1"])
        .arg(list.path())
        .status();
    assert!(status.unwrap().success());
    let origin = fs::read(list.path()).unwrap();
    xattr::set(&path, "com.apple.metadata:kMDItemWhereFroms", &origin).unwrap();
    let report = run(&path);
    assert_eq!(report.fact("Quarantine"), Some("Safari"));
    assert_eq!(
        report.fact("Downloaded from"),
        Some("https://example.com/a.txt")
    );
    let table = table(&report).unwrap();
    assert_eq!(table.rows.len(), 2 + usize::from(has_provenance(&path)));
    let row = table
        .rows
        .iter()
        .find(|row| row[0].text.contains("WhereFroms"));
    assert_eq!(
        row.unwrap()[2].text,
        "https://example.com/a.txt, https://example.com/"
    );
}

/// macOS adds the attribute to the files of some programs.
fn has_provenance(path: &Path) -> bool {
    xattr::get(path, "com.apple.provenance").unwrap().is_some()
}

#[test]
fn a_program_has_processors() {
    // `lipo -archs /bin/ls` gives `x86_64 arm64e`.
    let report = run(Path::new("/bin/ls"));
    assert_eq!(report.fact("Type"), Some("Mach-O file"));
    assert_eq!(
        report.fact("Processors"),
        Some("Intel (x86_64), Apple silicon (arm64e)")
    );
    assert_eq!(report.fact("Content"), Some("Program"));
    let (_folder, path) = file("a", b"\xca\xfe\xba\xbe\0\0\0\x02\xff\xff");
    assert_eq!(run(&path).fact("Processors"), None);
}

#[test]
fn a_folder_and_a_pipe_are_problems() {
    let folder = tempfile::tempdir().unwrap();
    let run = |path: PathBuf| {
        let input = Input::new("").with("source", vec![path]);
        testing::run(&FileInspector, input).unwrap_err()
    };
    assert!(
        run(folder.path().to_path_buf())
            .message
            .ends_with("is a folder.")
    );
    let pipe = folder.path().join("pipe");
    let status = Command::new("/usr/bin/mkfifo").arg(&pipe).status();
    assert!(status.unwrap().success());
    assert_eq!(run(pipe).message, "pipe is not a file with a content.");
}

#[test]
fn one_file_is_a_possible_input() {
    let (_folder, path) = file("a.png", PNG);
    let paths = [path.clone(), path];
    let recognition = FileInspector.recognize(Clip::Paths(&paths[..1])).unwrap();
    assert_eq!(recognition.description, "PNG image, 29 bytes");
    assert!(FileInspector.recognize(Clip::Paths(&paths)).is_none());
}
