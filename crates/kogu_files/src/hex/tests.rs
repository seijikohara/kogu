use std::{fs, path::PathBuf};

use kogu_tool::{Control, Input, Part, testing};
use tempfile::TempDir;

use super::*;

fn document(content: &[u8]) -> (TempDir, PathBuf, Document) {
    let folder = tempfile::tempdir().unwrap();
    let path = fs::canonicalize(folder.path()).unwrap().join("data.bin");
    fs::write(&path, content).unwrap();
    let document = Document::open(&path).unwrap();
    (folder, path, document)
}

fn all(document: &Document) -> Vec<u8> {
    let content = document.content();
    content.read(0..content.len()).unwrap()
}

#[test]
fn a_document_reads_a_range() {
    let (_folder, path, document) = document(b"0123456789");
    let content = document.content();
    assert_eq!(content.len(), 10);
    assert_eq!(content.read(2..5).unwrap(), b"234");
    assert_eq!(content.read(8..100).unwrap(), b"89");
    assert_eq!(content.read(50..100).unwrap(), b"");
    assert_eq!(document.path(), path);
    assert!(!document.is_changed());
}

#[test]
fn an_edit_changes_the_content() {
    let (_folder, path, mut document) = document(b"0123456789");
    assert_eq!(document.overwrite(2, b"ab").unwrap(), 2..4);
    assert_eq!(all(&document), b"01ab456789");
    assert_eq!(document.insert(4, b"XYZ").unwrap(), 4..7);
    assert_eq!(all(&document), b"01abXYZ456789");
    assert_eq!(document.remove(1..3).unwrap(), 1..1);
    assert_eq!(all(&document), b"0bXYZ456789");
    assert_eq!(document.content().read(1..6).unwrap(), b"bXYZ4");
    assert!(document.is_changed());
    // The file stays until the user saves the document.
    assert_eq!(fs::read(path).unwrap(), b"0123456789");
}

#[test]
fn an_edit_at_the_end_makes_the_content_longer() {
    let (_folder, _, mut document) = document(b"0123");
    document.overwrite(3, b"abc").unwrap();
    assert_eq!(all(&document), b"012abc");
    document.insert(6, b"!").unwrap();
    assert_eq!(all(&document), b"012abc!");
    assert!(document.insert(8, b"!").is_err());
    assert!(document.overwrite(8, b"!").is_err());
    assert!(document.remove(5..9).is_err());
    assert_eq!(all(&document), b"012abc!");
}

#[test]
fn an_empty_file_accepts_bytes() {
    let (_folder, _, mut document) = document(b"");
    assert!(document.content().is_empty());
    document.insert(0, b"a").unwrap();
    assert_eq!(all(&document), b"a");
    document.remove(0..1).unwrap();
    assert_eq!(all(&document), b"");
}

#[test]
fn each_edit_can_go_back_and_forward() {
    let (_folder, _, mut document) = document(b"0123456789");
    let mut states = vec![all(&document)];
    document.overwrite(0, b"ab").unwrap();
    states.push(all(&document));
    document.remove(3..6).unwrap();
    states.push(all(&document));
    document.insert(2, b"new").unwrap();
    states.push(all(&document));
    for state in states.iter().rev().skip(1) {
        assert!(document.undo().is_some());
        assert_eq!(&all(&document), state);
    }
    assert!(!document.is_changed() && !document.can_undo());
    assert_eq!(document.undo(), None);
    for state in states.iter().skip(1) {
        assert!(document.redo().is_some());
        assert_eq!(&all(&document), state);
    }
    assert_eq!(document.redo(), None);
    document.undo();
    document.overwrite(0, b"z").unwrap();
    assert!(!document.can_redo());
}

/// A list of bytes with the same edits is an independent model.
#[test]
fn many_edits_give_the_same_result_as_a_list() {
    let (_folder, path, mut document) = document(&[0; 300]);
    let mut model = vec![0_u8; 300];
    let mut state = 12_345_u64;
    let mut random = |limit: usize| {
        // The constants of Knuth's MMIX generator.
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(state >> 33).unwrap() % limit
    };
    for step in 0..2000 {
        let start = random(model.len() + 1);
        let bytes = vec![u8::try_from(step % 251).unwrap() + 1; random(9) + 1];
        match random(3) {
            0 => {
                document.insert(start as u64, &bytes).unwrap();
                model.splice(start..start, bytes);
            }
            1 => {
                document.overwrite(start as u64, &bytes).unwrap();
                let end = (start + bytes.len()).min(model.len());
                model.splice(start..end, bytes);
            }
            _ => {
                let end = (start + random(12)).min(model.len());
                document.remove(start as u64..end as u64).unwrap();
                model.drain(start..end);
            }
        }
        if step % 5 == 0 {
            document.undo();
            document.redo();
        }
    }
    assert_eq!(all(&document), model);
    document.save(&Control::default()).unwrap();
    assert_eq!(fs::read(&path).unwrap(), model);
    while document.undo().is_some() {}
    assert_eq!(all(&document), [0; 300]);
}

#[test]
fn the_document_knows_its_changed_ranges() {
    let (_folder, _, mut document) = document(b"0123456789");
    assert_eq!(document.changes(), []);
    document.overwrite(1, b"ab").unwrap();
    document.insert(5, b"XY").unwrap();
    document.remove(9..11).unwrap();
    assert_eq!(all(&document), b"0ab34XY569");
    let change = |range, original| Change { range, original };
    assert_eq!(
        document.changes(),
        [change(1..3, 1..3), change(5..7, 5..5), change(9..9, 7..9)]
    );
    document.undo();
    assert_eq!(document.changes().len(), 2);
}

#[test]
fn an_edit_without_a_difference_is_no_step() {
    let (_folder, _, mut document) = document(b"0123");
    document.overwrite(1, b"12").unwrap();
    document.insert(1, b"").unwrap();
    document.remove(2..2).unwrap();
    assert!(!document.can_undo() && !document.is_changed());
}

#[test]
fn a_folder_and_a_missing_file_do_not_open() {
    let folder = tempfile::tempdir().unwrap();
    assert!(Document::open(folder.path()).is_err());
    let problem = Document::open(&folder.path().join("missing")).unwrap_err();
    assert_eq!(problem.message, "missing does not exist.");
    // The file is sparse, so it uses no space on the disk.
    let large = folder.path().join("large");
    let file = fs::File::create(&large).unwrap();
    file.set_len(1_000_000_001).unwrap();
    let problem = Document::open(&large).unwrap_err();
    assert_eq!(problem.message, "large is larger than 1.00 GB.");
}

#[test]
fn the_tool_shows_the_start_of_the_file() {
    let (_folder, path, _) = document(&[7; 100_000]);
    let input = Input::new("").with("source", vec![path]);
    let report = testing::run(&HexEditor, input).unwrap();
    assert_eq!(report.fact("Size"), Some("100.0 KB"));
    let bytes = report.parts.iter().find_map(|part| match part {
        Part::Bytes(bytes) => Some(bytes),
        _ => None,
    });
    assert_eq!(bytes.unwrap().content.len(), 65_536);
}
