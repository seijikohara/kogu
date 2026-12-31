use std::fs;

use kogu_tool::Control;

use super::*;

fn content(bytes: &[u8]) -> (tempfile::TempDir, Document) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("data.bin");
    fs::write(&path, bytes).unwrap();
    let document = Document::open(&path).unwrap();
    (folder, document)
}

fn find(document: &Document, needle: &Needle, from: u64, direction: Direction) -> Option<u64> {
    let found = document
        .content()
        .find(needle, from, direction, &Control::default());
    found.unwrap().map(|found| found.range.start)
}

#[test]
fn a_search_runs_in_both_directions_and_continues_at_the_other_end() {
    let (_folder, document) = content(b"abc--abc--abc");
    let needle = Needle::text("abc", false).unwrap();
    let next = |from| find(&document, &needle, from, Direction::Forward);
    assert_eq!([next(0), next(1), next(6)], [Some(0), Some(5), Some(10)]);
    assert_eq!(next(11), Some(0));
    let previous = |from| find(&document, &needle, from, Direction::Backward);
    assert_eq!(
        [previous(13), previous(10), previous(5)],
        [Some(10), Some(5), Some(0)]
    );
    assert_eq!(previous(0), Some(10));
    let control = Control::default();
    let found = document
        .content()
        .find(&needle, 11, Direction::Forward, &control);
    assert!(found.unwrap().unwrap().has_wrapped);
    let missing = Needle::text("abd", false).unwrap();
    assert_eq!(find(&document, &missing, 0, Direction::Forward), None);
    assert_eq!(find(&document, &missing, 9, Direction::Backward), None);
}

#[test]
fn a_search_finds_a_match_between_two_blocks_and_in_an_edit() {
    let mut bytes = vec![0; 3 * search::BLOCK];
    let place = search::BLOCK - 2;
    bytes[place..place + 4].copy_from_slice(b"KOGU");
    let (_folder, mut document) = content(&bytes);
    let needle = Needle::text("KOGU", false).unwrap();
    assert_eq!(
        find(&document, &needle, 0, Direction::Forward),
        Some(place as u64)
    );
    let end = document.content().len();
    assert_eq!(
        find(&document, &needle, end, Direction::Backward),
        Some(place as u64)
    );
    document.overwrite(place as u64, b"k").unwrap();
    assert_eq!(find(&document, &needle, 0, Direction::Forward), None);
    document.insert(10, b"GU").unwrap();
    document.insert(10, b"KO").unwrap();
    assert_eq!(find(&document, &needle, 0, Direction::Forward), Some(10));
}

#[test]
fn a_search_can_ignore_the_case() {
    let (_folder, document) = content("x Kogu 値".as_bytes());
    let needle = Needle::text("kOGU", true).unwrap();
    assert_eq!(find(&document, &needle, 0, Direction::Forward), Some(2));
    let needle = Needle::text("kOGU", false).unwrap();
    assert_eq!(find(&document, &needle, 0, Direction::Forward), None);
    let needle = Needle::text("値", true).unwrap();
    assert_eq!(find(&document, &needle, 0, Direction::Forward), Some(7));
}

#[test]
fn a_hexadecimal_text_is_a_list_of_bytes() {
    let expected = Some(Needle::bytes(vec![0xDE, 0xAD, 0xBE, 0xEF]).unwrap());
    for text in [
        "deadbeef",
        "DE AD BE EF",
        "0xDE, 0xAD, 0xBE, 0xEF",
        "de:ad:be:ef",
    ] {
        assert_eq!(Needle::hexadecimal(text).ok(), expected, "{text}");
    }
    assert_eq!(parse_hexadecimal("0").unwrap_err().place, Some(0..1));
    assert_eq!(parse_hexadecimal("00 0g").unwrap_err().place, Some(4..5));
    assert_eq!(parse_hexadecimal("00 値").unwrap_err().place, Some(3..6));
    assert!(Needle::hexadecimal("").is_err());
    assert!(Needle::text("", false).is_err());
}

#[test]
fn the_values_have_both_orders() {
    // `python3 -c "import struct; print(struct.unpack('<h', bytes.fromhex('00c0')))"` and
    // the same call for each other type give the numbers.
    let (_folder, document) = content(&[0x00, 0xC0, 0x49, 0x40, 0xFB, 0x21, 0x09, 0x40]);
    let values = document.content().values(0).unwrap();
    let row = |name: &str| {
        let row = values.numbers.iter().find(|row| row.name == name).unwrap();
        (row.little.clone().unwrap(), row.big.clone().unwrap())
    };
    let pair = |little: &str, big: &str| (little.to_owned(), big.to_owned());
    assert_eq!(row("Int8"), pair("0", "0"));
    assert_eq!(row("Int16"), pair("-16384", "192"));
    assert_eq!(row("UInt16"), pair("49152", "192"));
    assert_eq!(row("UInt32"), pair("1078575104", "12601664"));
    assert_eq!(row("Int32"), pair("1078575104", "12601664"));
    assert_eq!(
        row("Int64"),
        pair("4614256656216866816", "54123738968426816")
    );
    assert_eq!(
        row("UInt64"),
        pair("4614256656216866816", "54123738968426816")
    );
    assert_eq!(row("Float32").0, "3.1523438");
    assert_eq!(row("Float64").0, "3.1415925047404016");
    assert_eq!(values.character, Some('\0'));
}

#[test]
fn the_values_at_the_end_are_incomplete() {
    let (_folder, document) = content("a値".as_bytes());
    let values = document.content().values(1).unwrap();
    assert_eq!(values.character, Some('値'));
    let has_value: Vec<_> = values
        .numbers
        .iter()
        .map(|row| row.little.is_some())
        .collect();
    assert_eq!(has_value.iter().filter(|has_value| **has_value).count(), 4);
    assert_eq!(document.content().values(2).unwrap().character, None);
    let values = document.content().values(4).unwrap();
    assert!(values.numbers.iter().all(|row| row.big.is_none()));
}
