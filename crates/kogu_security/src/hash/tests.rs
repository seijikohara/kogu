use std::{fs, path::PathBuf};

use kogu_tool::{
    Clip, Confidence, Control, Input, Part, Problem, Report, Table, Tone, Tool as _, Trigger,
    testing,
};
use tempfile::TempDir;

use super::*;

const FOX: &str = "The quick brown fox jumps over the lazy dog";
const FOX_SHA256: &str = "d7a8fbb307d7809469ca9abcb0082e4f8d5651e46d3cdb762d02d0bf37c9e592";

fn one(source: &str) -> Input {
    Input::new(ONE).with("source", source)
}

fn run(input: Input) -> Report {
    testing::run(&Hash, input).unwrap()
}

fn notes(report: &Report) -> Vec<(Tone, &str)> {
    let notes = report.parts.iter().filter_map(|part| match part {
        Part::Note(note) => Some((note.tone, note.text.as_str())),
        _ => None,
    });
    notes.collect()
}

fn table(report: &Report) -> &Table {
    let table = report.parts.iter().find_map(|part| match part {
        Part::Table(table) => Some(table),
        _ => None,
    });
    table.unwrap()
}

/// Returns the bytes that the test vectors of BLAKE3 use.
fn pattern(length: usize) -> Vec<u8> {
    (0..length).map(|index| (index % 251) as u8).collect()
}

/// `openssl dgst` and the module `zlib` of Python calculated the values.
#[test]
fn a_text_has_each_hash() {
    let report = run(one(FOX));
    for (name, hash) in [
        ("MD5", "9e107d9d372bb6826bd81d3542a419d6"),
        ("SHA-1", "2fd4e1c67a2d28fced849ee1bb76e7391b93eb12"),
        ("SHA-256", FOX_SHA256),
        (
            "SHA-384",
            "ca737f1014a48f4c0b6dd43cb177b0afd9e5169367544c494011e3317dbf9a509cb1e5dc1e85a941bbee3d7f2afbc9b1",
        ),
        (
            "SHA-512",
            "07e547d9586f6a73f73fbac0435ed76951218fb7d0c8d788a309d785436bbb642e93a252a954f23912547d1e8a3b5ed6e1bfd7097821233fa0538f3db854fee6",
        ),
        (
            "SHA3-256",
            "69070dda01975c8c120c3aada1b282394e7f032fa9cf32f4cb2259a0897dfc04",
        ),
        (
            "SHA3-512",
            "01dedd5de4ef14642445ba5f5b97c15e47b9ad931326e4b0727cd94cefc44fff23f07bf543139939b49128caf436dc1bdee54fcb24023a08d9403f9b4bf0d450",
        ),
        ("CRC32", "414fa339"),
    ] {
        assert_eq!(report.fact(name), Some(hash), "{name}");
    }
    assert!(notes(&report).is_empty());
}

/// The BLAKE3 values come from `test_vectors.json` of the BLAKE3 team. `hashlib` and
/// `zlib` of Python calculated the others.
#[test]
fn a_file_has_the_hash_of_its_bytes() {
    let folder = TempDir::new().unwrap();
    for (length, blake3, sha256, crc32) in [
        (
            3,
            "e1be4d7a8ab5560aa4199eea339849ba8e293d55ca0a81006726d184519e647f",
            "ae4b3280e56e2faf83f414a6e3dabe9d5fbe18976544c05fed121accb85b53fc",
            "0854897f",
        ),
        (
            1025,
            "d00278ae47eb27b34faecf67b4fe263f82d5412916c1ffd97c8cb7fb814b8444",
            "bc0b6b10b89b9487a12fda2a8cc13194e7091c217aabf8b92846274026f4bcd0",
            "4e700dfb",
        ),
        (
            102_400,
            "bc3e3d41a1146b069abffad3c0d44860cf664390afce4d9661f7902e7943e085",
            "74588b7f0bcc354ac14d9cf199fa3a20c05f0c7293b9075b2f2e146e718de800",
            "5cc1ce13",
        ),
    ] {
        let path = folder.path().join(length.to_string());
        fs::write(&path, pattern(length)).unwrap();
        let report = run(Input::new(ONE).with("source", vec![path]));
        assert_eq!(report.fact("BLAKE3"), Some(blake3), "{length}");
        assert_eq!(report.fact("SHA-256"), Some(sha256), "{length}");
        assert_eq!(report.fact("CRC32"), Some(crc32), "{length}");
    }
}

/// `openssl dgst -hmac key` calculated the values.
#[test]
fn a_key_changes_the_hashes_to_hmac() {
    let report = run(one(FOX).with("secret", "key"));
    for (name, hash) in [
        ("HMAC-MD5", "80070713463e7749b90c2dc24911e275"),
        (
            "HMAC-SHA-256",
            "f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8",
        ),
        (
            "HMAC-SHA3-256",
            "8c6e0683409427f8931711b10ca92a506eb1fafa48fadd66d76126f47ac2c333",
        ),
        (
            "HMAC-SHA3-512",
            "237a35049c40b3ef5ddd960b3dc893d8284953b9a4756611b1b61bffcf53edd979f93547db714b06ef0a692062c609b70208ab8d4a280ceee40ed8100f293063",
        ),
        (
            "HMAC-SHA-512",
            "b42af09057bac1e2d41708e48a902e09b5ff7f12ab428a4fe86653c73dd248fb82f948a549f7b791a5b41915ee4d1ec3935357e4e2317250d0372afa2ebeeb3a",
        ),
    ] {
        assert_eq!(report.fact(name), Some(hash), "{name}");
    }
    assert_eq!(report.fact("BLAKE3"), None);
    assert_eq!(report.fact("HMAC-CRC32"), None);
}

#[test]
fn an_expected_hash_finds_the_method() {
    let conclusion = |expected: &str| {
        let report = run(one(FOX).with("expected", expected));
        let (tone, text) = notes(&report)[0];
        (tone, text.to_owned())
    };
    let good = (Tone::Good, "The SHA-256 hash is correct.".to_owned());
    for expected in [
        FOX_SHA256.to_owned(),
        FOX_SHA256.to_uppercase(),
        format!("  {FOX_SHA256}\n"),
        format!("{FOX_SHA256}  fox.txt"),
        format!("sha256:{FOX_SHA256}"),
        format!("SHA256 (fox.txt) = {FOX_SHA256}"),
        format!("SHA2-256(fox.txt)= {FOX_SHA256}"),
        "d7 a8 fb b3 07 d7 80 94 69 ca 9a bc b0 08 2e 4f 8d 56 51 e4 6d 3c db 76 2d 02 d0 bf 37 c9 e5 92".to_owned(),
        "D7:A8:FB:B3:07:D7:80:94:69:CA:9A:BC:B0:08:2E:4F:8D:56:51:E4:6D:3C:DB:76:2D:02:D0:BF:37:C9:E5:92".to_owned(),
    ] {
        assert_eq!(conclusion(&expected), good, "{expected}");
    }
    let (tone, text) = conclusion(&FOX_SHA256.replace('d', "e"));
    assert_eq!(tone, Tone::Bad);
    assert_eq!(
        text,
        "The expected hash is different from the SHA-256, SHA3-256, and BLAKE3 hashes."
    );
    let (tone, text) = conclusion("abcd");
    assert_eq!(tone, Tone::Caution);
    assert_eq!(
        text,
        "The expected hash has 4 digits. No method of the tool has a hash with that length."
    );
    let (tone, text) = conclusion("no hash");
    assert_eq!(tone, Tone::Caution);
    assert!(text.contains("hexadecimal"), "{text}");
}

/// Creates two files and returns their paths.
fn two_files(folder: &TempDir) -> Vec<PathBuf> {
    let inner = folder.path().join("inner");
    fs::create_dir(&inner).unwrap();
    let paths = vec![folder.path().join("fox.txt"), inner.join("three bytes")];
    fs::write(&paths[0], FOX).unwrap();
    fs::write(&paths[1], pattern(3)).unwrap();
    paths
}

/// The hash of three bytes, from `shasum -a 256`.
const THREE_SHA256: &str = "ae4b3280e56e2faf83f414a6e3dabe9d5fbe18976544c05fed121accb85b53fc";

#[test]
fn several_files_have_the_form_of_shasum() {
    let folder = TempDir::new().unwrap();
    let report = run(Input::new(FILES).with("paths", two_files(&folder)));
    assert_eq!(
        report.first_text(),
        format!("{FOX_SHA256}  fox.txt\n{THREE_SHA256}  inner/three bytes\n")
    );
    let table = table(&report);
    assert_eq!(table.rows[0][0].text, "fox.txt");
    assert_eq!(table.rows[0][1].text, "43 bytes");
    assert_eq!(table.rows[0][2].text, FOX_SHA256);
    assert_eq!(table.columns.len(), 3);
}

#[test]
fn a_checksum_file_confirms_the_files() {
    let folder = TempDir::new().unwrap();
    let paths = two_files(&folder);
    let check = |checksums: String| {
        let input = Input::new(FILES).with("paths", paths.clone());
        run(input.with("checksums", checksums))
    };
    for checksums in [
        format!("{FOX_SHA256}  fox.txt\n{THREE_SHA256}  inner/three bytes\n"),
        format!("{FOX_SHA256} *./fox.txt\r\n{THREE_SHA256} *three bytes\r\n"),
        format!("SHA256 (fox.txt) = {FOX_SHA256}\nSHA256 (three bytes) = {THREE_SHA256}\n"),
        format!("SHA2-256(fox.txt)= {FOX_SHA256}\nSHA2-256(three bytes)= {THREE_SHA256}\n"),
    ] {
        let report = check(checksums.clone());
        let expected = (Tone::Good, "All 2 files are correct.");
        assert_eq!(notes(&report), [expected], "{checksums}");
        assert_eq!(table(&report).rows[1][3].text, "Correct");
    }

    let report = check(format!(
        "# comment\n{THREE_SHA256}  fox.txt\n{THREE_SHA256}  missing.txt\nno hash\n"
    ));
    let texts = notes(&report);
    assert_eq!(texts[0], (Tone::Bad, "1 of 2 files is different."));
    assert!(texts.iter().any(|(_, text)| text.contains("missing.txt")));
    assert!(texts.iter().any(|(_, text)| text.contains("1 line ")));
    let rows = &table(&report).rows;
    assert_eq!(rows[0][3].text, "Different");
    assert_eq!(rows[0][3].tone, Tone::Bad);
    assert_eq!(rows[1][3].text, "No checksum");
}

#[test]
fn a_checksum_file_can_have_another_method() {
    let folder = TempDir::new().unwrap();
    let path = two_files(&folder).remove(0);
    let input = Input::new(FILES).with("paths", vec![path]);
    let checksums = "SHA1 (fox.txt) = 2fd4e1c67a2d28fced849ee1bb76e7391b93eb12";
    let report = run(input.clone().with("checksums", checksums));
    let (tone, text) = notes(&report)[0];
    assert_eq!(tone, Tone::Caution);
    assert_eq!(
        text,
        "The checksum file contains SHA-1 hashes. Select the algorithm SHA-1."
    );
    let input = input.with_choice("algorithm", "sha1");
    let report = run(input.clone().with("checksums", checksums));
    assert_eq!(notes(&report), [(Tone::Good, "The file is correct.")]);
    // Some projects publish only the hash.
    let only_hash = "2FD4E1C67A2D28FCED849EE1BB76E7391B93EB12\n";
    let report = run(input.with("checksums", only_hash));
    assert_eq!(notes(&report), [(Tone::Good, "The file is correct.")]);
}

/// `shasum` starts a line with a backslash if the name contains a line break.
#[test]
fn a_name_can_have_a_line_break() {
    let folder = TempDir::new().unwrap();
    let path = folder.path().join("a\nb\\c");
    fs::write(&path, FOX).unwrap();
    let line = format!("\\{FOX_SHA256}  a\\nb\\\\c\n");
    let input = Input::new(FILES).with("paths", vec![path]);
    let report = run(input.with("checksums", line.clone()));
    assert_eq!(report.first_text(), line);
    assert_eq!(notes(&report), [(Tone::Good, "The file is correct.")]);
}

#[test]
fn a_missing_file_does_not_stop_the_others() {
    let folder = TempDir::new().unwrap();
    let mut paths = two_files(&folder);
    paths.push(folder.path().join("missing"));
    paths.push(folder.path().to_owned());
    let report = run(Input::new(FILES).with("paths", paths));
    let bad = notes(&report);
    assert_eq!(bad[0], (Tone::Bad, "2 of 4 files are not readable."));
    assert_eq!(report.first_text().lines().count(), 2);
    assert_eq!(table(&report).rows[2][2].tone, Tone::Bad);

    let folder = Input::new(ONE).with("source", vec![folder.path().to_owned()]);
    let problem: Problem = testing::run(&Hash, folder).unwrap_err();
    assert!(problem.message.contains("is a folder"), "{problem:?}");
}

#[test]
fn a_large_file_shows_its_progress_and_stops() {
    let folder = TempDir::new().unwrap();
    let path = folder.path().join("large");
    // The file has no blocks on the disk.
    let file = fs::File::create(&path).unwrap();
    file.set_len(10_000_000_000).unwrap();
    let input = testing::complete(&Hash, Input::new(ONE).with("source", vec![path]));
    let control = Control::default();
    std::thread::scope(|scope| {
        let run = scope.spawn(|| Hash.run(&input, &control));
        while control.progress().is_none_or(|progress| progress.done == 0) {
            assert!(!run.is_finished());
            std::thread::yield_now();
        }
        control.cancel();
        assert!(run.join().unwrap().unwrap_err().is_canceled());
    });
    assert_eq!(control.progress().unwrap().total, Some(10_000_000_000));
}

#[test]
fn only_a_file_waits_for_a_click() {
    assert_eq!(Hash.trigger(&one("a")), Trigger::Live);
    let file = Input::new(ONE).with("source", vec![PathBuf::from("/a")]);
    assert!(matches!(Hash.trigger(&file), Trigger::Request { .. }));
    let files = Input::new(FILES);
    assert!(matches!(Hash.trigger(&files), Trigger::Request { .. }));
}

#[test]
fn the_start_page_knows_the_length_of_a_hash() {
    let recognition = Hash.recognize(Clip::Text(FOX_SHA256)).unwrap();
    assert_eq!(recognition.confidence, Confidence::Possible);
    assert_eq!(recognition.description, "SHA-256, SHA3-256, or BLAKE3 hash");
    assert_eq!(recognition.input.text("expected"), FOX_SHA256);
    let description = |length: usize| {
        let text = "a1".repeat(length / 2);
        let recognition = Hash.recognize(Clip::Text(&text))?;
        Some(recognition.description)
    };
    assert_eq!(description(32).as_deref(), Some("MD5 hash"));
    assert_eq!(description(40).as_deref(), Some("SHA-1 hash"));
    assert_eq!(description(96).as_deref(), Some("SHA-384 hash"));
    assert_eq!(
        description(128).as_deref(),
        Some("SHA-512 or SHA3-512 hash")
    );
    // Eight digits are more often another number.
    assert_eq!(description(8), None);
    assert_eq!(description(34), None);
    assert!(Hash.recognize(Clip::Text(&"g".repeat(32))).is_none());
}

/// `shasum --tag` wrote the lines for the same names.
#[test]
fn a_line_with_a_method_can_have_a_special_name() {
    let folder = TempDir::new().unwrap();
    let paths = ["ba\\ck.txt", "li\nne.txt"].map(|name| folder.path().join(name));
    for path in &paths {
        fs::write(path, FOX).unwrap();
    }
    let checksums =
        format!("\\SHA256 (ba\\\\ck.txt) = {FOX_SHA256}\n\\SHA256 (li\\nne.txt) = {FOX_SHA256}\n");
    let input = Input::new(FILES).with("paths", paths.to_vec());
    let report = run(input.with("checksums", checksums));
    assert_eq!(notes(&report), [(Tone::Good, "All 2 files are correct.")]);
    let expected = format!("\\SHA256 (ba\\\\ck.txt) = {FOX_SHA256}");
    let report = run(one(FOX).with("expected", expected));
    assert_eq!(notes(&report)[0].0, Tone::Good);
}

/// `unicodedata.normalize` of Python returned the two forms of the name. The file system of
/// macOS treats them as the same name.
#[test]
fn a_name_can_have_another_form_of_unicode() {
    let (composed, decomposed) = ("\u{30ac}.txt", "\u{30ab}\u{3099}.txt");
    for (file, name) in [(composed, decomposed), (decomposed, composed)] {
        let folder = TempDir::new().unwrap();
        let inner = folder.path().join(file);
        fs::create_dir(&inner).unwrap();
        let paths = vec![inner.join(file), inner.join("other")];
        for path in &paths {
            fs::write(path, FOX).unwrap();
        }
        let checksums = format!("{FOX_SHA256}  {name}/{name}\n{FOX_SHA256}  other\n");
        let input = Input::new(FILES).with("paths", paths);
        let report = run(input.with("checksums", checksums));
        assert_eq!(notes(&report), [(Tone::Good, "All 2 files are correct.")]);
    }
}
