use std::{
    fs,
    io::Write as _,
    os::unix::fs::{PermissionsExt as _, symlink},
    path::{Path, PathBuf},
    process::Command,
};

use kogu_tool::{
    Clip, Confidence, Control, Input, Part, Problem, Report, Tone, Tool as _, TreeNode, Trigger,
    testing,
};
use tempfile::TempDir;

use super::Archive;

/// Creates a folder with files for an archive.
fn source() -> (TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(folder.path()).unwrap();
    fs::create_dir_all(root.join("data/docs")).unwrap();
    fs::write(root.join("data/docs/readme.txt"), "text\n".repeat(200)).unwrap();
    fs::write(root.join("data/run"), "#!/bin/sh\n").unwrap();
    fs::set_permissions(root.join("data/run"), fs::Permissions::from_mode(0o755)).unwrap();
    symlink("docs/readme.txt", root.join("data/link")).unwrap();
    (folder, root)
}

fn command(program: &str, arguments: &[&str], folder: &Path) {
    let output = Command::new(program)
        .args(arguments)
        .current_dir(folder)
        // Without the setting, `tar` adds files with the extended attributes.
        .env("COPYFILE_DISABLE", "1")
        .output();
    let output = output.unwrap();
    assert!(output.status.success(), "{output:?}");
}

fn try_run(path: &Path) -> Result<Report, Problem> {
    testing::run(
        &Archive,
        Input::new("").with("source", vec![path.to_path_buf()]),
    )
}

fn run(path: &Path) -> Report {
    try_run(path).unwrap()
}

fn notes(report: &Report, tone: Tone) -> Vec<&str> {
    let notes = report.parts.iter().filter_map(|part| match part {
        Part::Note(note) if note.tone == tone => Some(note.text.as_str()),
        _ => None,
    });
    notes.collect()
}

fn lines(nodes: &[TreeNode], level: usize, lines: &mut Vec<String>) {
    for node in nodes {
        let line = format!("{}{} | {}", "  ".repeat(level), node.label, node.detail);
        lines.push(line);
        self::lines(&node.children, level + 1, lines);
    }
}

fn tree(report: &Report) -> Vec<String> {
    let mut result = Vec::new();
    for part in &report.parts {
        if let Part::Tree(tree) = part {
            lines(&tree.roots, 0, &mut result);
        }
    }
    result
}

const TREE: [&str; 5] = [
    "data | 1.01 KB",
    "  docs | 1.00 KB",
    "    readme.txt | 1.00 KB",
    "  link | link to docs/readme.txt",
    "  run | 10 bytes, executable",
];

#[test]
fn the_programs_of_macos_create_readable_archives() {
    let (_folder, root) = source();
    command("/usr/bin/zip", &["-qry", "a.zip", "data"], &root);
    for (name, option) in [
        ("a.tar", "-cf"),
        ("a.tgz", "-czf"),
        ("a.tar.bz2", "-cjf"),
        ("a.tar.xz", "-cJf"),
    ] {
        command("/usr/bin/tar", &[option, name, "data"], &root);
    }
    let formats = [
        ("a.zip", "ZIP"),
        ("a.tar", "tar"),
        ("a.tgz", "tar with gzip"),
        ("a.tar.bz2", "tar with bzip2"),
        ("a.tar.xz", "tar with xz"),
    ];
    for (name, format) in formats {
        let report = run(&root.join(name));
        assert_eq!(report.fact("Format"), Some(format));
        assert_eq!(report.fact("Files"), Some("2"), "{name}");
        assert_eq!(report.fact("Folders"), Some("2"), "{name}");
        assert_eq!(report.fact("Size of the content"), Some("1.01 KB"));
        assert_eq!(report.fact("Encryption"), Some("None"));
        assert_eq!(tree(&report), TREE, "{name}");
        assert_eq!(notes(&report, Tone::Good).len(), 1, "{name}");
        assert_eq!(
            notes(&report, Tone::Plain),
            ["The archive contains 1 executable file."]
        );
    }
}

#[test]
fn a_7z_archive_has_a_list_without_the_targets_of_links() {
    let (_folder, root) = source();
    command(
        "/usr/bin/tar",
        &["--format=7zip", "-cf", "a.7z", "data"],
        &root,
    );
    let report = run(&root.join("a.7z"));
    assert_eq!(report.fact("Format"), Some("7z"));
    assert_eq!(report.fact("Files"), Some("2"));
    let tree = tree(&report);
    assert_eq!(tree[0..3], TREE[0..3]);
    assert_eq!(tree[3], "  link | link");
    assert_eq!(
        notes(&report, Tone::Caution),
        ["Kogu cannot read the target of 1 link."]
    );
}

/// Creates a Zstandard file without compression. RFC 8878 defines the bytes.
fn zstandard(content: &[u8]) -> Vec<u8> {
    let mut file = vec![0x28, 0xB5, 0x2F, 0xFD, 0xA0];
    file.extend(u32::try_from(content.len()).unwrap().to_le_bytes());
    let blocks = content.chunks(100_000);
    let last = blocks.len() - 1;
    for (index, block) in blocks.enumerate() {
        let header = u32::try_from(block.len()).unwrap() << 3 | u32::from(index == last);
        file.extend(&header.to_le_bytes()[..3]);
        file.extend(block);
    }
    file
}

#[test]
fn a_tar_archive_can_have_zstandard_data() {
    let (_folder, root) = source();
    command("/usr/bin/tar", &["-cf", "a.tar", "data"], &root);
    let content = fs::read(root.join("a.tar")).unwrap();
    fs::write(root.join("a.tar.zst"), zstandard(&content)).unwrap();
    let report = run(&root.join("a.tar.zst"));
    assert_eq!(report.fact("Format"), Some("tar with Zstandard"));
    assert_eq!(tree(&report), TREE);
}

#[test]
fn a_path_outside_the_archive_is_dangerous() {
    let (_folder, root) = source();
    let absolute = root.join("data/run");
    let absolute = absolute.to_str().unwrap();
    let docs = root.join("data/docs");
    command("/usr/bin/tar", &["-P", "-cf", "../up.tar", "../run"], &docs);
    let report = run(&root.join("data/up.tar"));
    assert_eq!(
        notes(&report, Tone::Bad),
        ["1 path leads out of the folder of the archive, such as ../run."]
    );
    command(
        "/usr/bin/tar",
        &["-P", "-czf", "absolute.tgz", absolute],
        &root,
    );
    let report = run(&root.join("absolute.tgz"));
    assert!(notes(&report, Tone::Bad)[0].contains(absolute));
    assert_eq!(notes(&report, Tone::Good), Vec::<&str>::new());
}

#[test]
fn a_link_outside_the_archive_is_dangerous() {
    let (_folder, root) = source();
    symlink("../../secret", root.join("data/docs/inside then out")).unwrap();
    symlink("../run", root.join("data/docs/inside")).unwrap();
    symlink("/etc/hosts", root.join("data/absolute")).unwrap();
    command("/usr/bin/zip", &["-qry", "a.zip", "data"], &root);
    command("/usr/bin/tar", &["-cf", "a.tar", "data"], &root);
    for name in ["a.zip", "a.tar"] {
        let report = run(&root.join(name));
        let notes = notes(&report, Tone::Bad);
        // The archive contains `data`, so `../../secret` from `data/docs` stays inside.
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].starts_with("1 link points out of"), "{notes:?}");
        assert!(notes[0].contains("data/absolute → /etc/hosts"), "{notes:?}");
    }
    symlink("../../../secret", root.join("data/docs/out")).unwrap();
    command("/usr/bin/tar", &["-cf", "b.tar", "data"], &root);
    let report = run(&root.join("b.tar"));
    assert!(notes(&report, Tone::Bad)[0].starts_with("2 links point out of"));
}

#[test]
fn an_extreme_compression_is_a_caution() {
    let (_folder, root) = source();
    fs::write(root.join("zeros"), vec![0; 20_000_000]).unwrap();
    command("/usr/bin/zip", &["-q", "a.zip", "zeros"], &root);
    command("/usr/bin/tar", &["-czf", "a.tgz", "zeros"], &root);
    for name in ["a.zip", "a.tgz"] {
        let report = run(&root.join(name));
        let notes = notes(&report, Tone::Caution);
        assert!(notes[0].contains("times larger"), "{name}: {notes:?}");
    }
}

#[test]
fn an_encrypted_archive_still_has_a_list() {
    let (_folder, root) = source();
    command(
        "/usr/bin/zip",
        &["-qr", "-P", "invented", "a.zip", "data"],
        &root,
    );
    let report = run(&root.join("a.zip"));
    assert_eq!(report.fact("Encryption"), Some("3 of 3 files"));
    // The names of the second archive are also encrypted.
    for hides_names in [false, true] {
        let path = root.join("a.7z");
        let mut writer = sevenz_rust2::ArchiveWriter::create(&path).unwrap();
        let options = sevenz_rust2::encoder_options::AesEncoderOptions::new("invented".into());
        writer.set_content_methods(vec![
            options.into(),
            sevenz_rust2::EncoderMethod::LZMA2.into(),
        ]);
        writer.set_encrypt_header(hides_names);
        let entry = sevenz_rust2::ArchiveEntry::new_file("a.txt");
        writer
            .push_archive_entry(entry, Some(&b"text"[..]))
            .unwrap();
        writer.finish().unwrap();
        if hides_names {
            let problem = try_run(&path).unwrap_err();
            assert_eq!(problem.message, "The names in a.7z are encrypted.");
        } else {
            assert_eq!(run(&path).fact("Encryption"), Some("1 of 1 file"));
        }
    }
}

#[test]
fn a_japanese_name_can_have_an_old_encoding() {
    let (_folder, root) = source();
    // `printf '日本語の文章.txt' | iconv -t SHIFT_JIS | xxd -p` gives the bytes. `zip`
    // writes them without the mark for UTF-8.
    let name = b"\x93\xfa\x96\x7b\x8c\xea\x82\xcc\x95\xb6\x8f\xcd.txt";
    let placeholder = "x".repeat(name.len());
    fs::write(root.join(&placeholder), "a").unwrap();
    command("/usr/bin/zip", &["-qX", "a.zip", &placeholder], &root);
    let mut content = fs::read(root.join("a.zip")).unwrap();
    while let Some(place) = content
        .windows(name.len())
        .position(|part| part == placeholder.as_bytes())
    {
        content[place..place + name.len()].copy_from_slice(name);
    }
    fs::write(root.join("a.zip"), content).unwrap();
    let report = run(&root.join("a.zip"));
    assert_eq!(tree(&report), ["日本語の文章.txt | 1 byte"]);
    assert_eq!(report.fact("Encoding of the names"), Some("Shift_JIS"));
}

#[test]
fn a_damaged_archive_shows_its_readable_part() {
    let (_folder, root) = source();
    fs::write(root.join("data/z.bin"), vec![1; 100_000]).unwrap();
    let order = ["-cf", "a.tar", "data/docs", "data/z.bin"];
    command("/usr/bin/tar", &order, &root);
    let content = fs::read(root.join("a.tar")).unwrap();
    let mut file = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::none());
    file.write_all(&content).unwrap();
    let file = file.finish().unwrap();
    fs::write(root.join("cut.tgz"), &file[..60_000]).unwrap();
    let report = run(&root.join("cut.tgz"));
    assert!(notes(&report, Tone::Bad)[0].starts_with("The archive is damaged after"));
    assert!(tree(&report).iter().any(|line| line.contains("readme.txt")));
    command("/usr/bin/zip", &["-qr", "a.zip", "data"], &root);
    let content = fs::read(root.join("a.zip")).unwrap();
    fs::write(root.join("cut.zip"), &content[..content.len() / 2]).unwrap();
    assert!(try_run(&root.join("cut.zip")).is_err());
}

#[test]
fn a_long_name_uses_little_memory() {
    // The header declares a name with 1 GB. The data are zeros.
    let mut header = tar::Header::new_gnu();
    header.set_entry_type(tar::EntryType::GNULongName);
    header.set_size(1_000_000_000);
    header.set_cksum();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.tar");
    let mut file = fs::File::create(&path).unwrap();
    file.write_all(header.as_bytes()).unwrap();
    file.set_len(1_000_000_512).unwrap();
    assert!(try_run(&path).is_err());
}

#[test]
fn a_deep_path_is_no_danger_for_the_app() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.tar");
    let mut builder = tar::Builder::new(fs::File::create(&path).unwrap());
    let mut header = tar::Header::new_gnu();
    header.set_size(0);
    builder
        .append_data(&mut header, "a/".repeat(20_000) + "b", &b""[..])
        .unwrap();
    builder.finish().unwrap();
    let lines = tree(&run(&path));
    assert_eq!(lines.len(), 64);
    assert!(lines[63].len() < 1000);
}

#[test]
fn a_file_without_a_list_is_a_problem() {
    let (_folder, root) = source();
    command("/usr/bin/gzip", &["-k", "data/docs/readme.txt"], &root);
    let problem = try_run(&root.join("data/docs/readme.txt.gz")).unwrap_err();
    assert_eq!(
        problem.message,
        "readme.txt.gz contains one compressed file and no archive."
    );
    let problem = try_run(&root.join("data/run")).unwrap_err();
    assert_eq!(problem.message, "run is not an archive that Kogu can read.");
    fs::write(root.join("empty.zip"), "").unwrap();
    assert!(try_run(&root.join("empty.zip")).is_err());
}

#[test]
fn a_large_compressed_archive_waits_for_a_click() {
    let folder = tempfile::tempdir().unwrap();
    let trigger = |name: &str| {
        let path = folder.path().join(name);
        fs::File::create(&path)
            .unwrap()
            .set_len(60_000_000)
            .unwrap();
        Archive.trigger(&Input::new("").with("source", vec![path]))
    };
    assert_eq!(trigger("a.tar.gz"), Trigger::Request { label: "List" });
    assert_eq!(trigger("a.zip"), Trigger::Live);
    assert_eq!(trigger("a.tar"), Trigger::Live);
    assert_eq!(Archive.trigger(&Input::new("")), Trigger::Live);
}

#[test]
fn an_archive_has_a_typical_extension() {
    let (_folder, root) = source();
    let recognize = |name: &str| {
        let path = root.join(name);
        fs::write(&path, "x").unwrap();
        Archive.recognize(Clip::Paths(&[path]))
    };
    let recognition = recognize("A.TAR.GZ").unwrap();
    assert_eq!(recognition.confidence, Confidence::Likely);
    assert_eq!(recognition.description, "Archive with 1 byte");
    assert!(recognize("a.zip").is_some() && recognize("a.7z").is_some());
    assert!(recognize("a.gz").is_none() && recognize("a.txt").is_none());
    let control = Control::default();
    control.cancel();
    let input = Input::new("").with("source", vec![root.join("a.zip")]);
    assert!(Archive.run(&input, &control).unwrap_err().is_canceled());
}
