use std::path::{Path, PathBuf};

use kogu_tool::{
    Clip, Confidence, Input, Part, Problem, Report, Start, Table, Tone, Tool as _, testing,
};

use super::*;
use crate::clock::Clock;

macro_rules! fixture {
    ($name:literal) => {
        concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/open_pgp/", $name)
    };
}

// The keys of Alice and Bob are the public examples of `draft-bre-openpgp-samples-01`.
// The keys with version 6 are the public examples of RFC 9580, appendix A.3 and A.5.
const ALICE: &str = include_str!(fixture!("alice.asc"));
const ALICE_PRIVATE: &str = include_str!(fixture!("alice_private.asc"));
const ALICE_REVOCATION: &str = include_str!(fixture!("alice_revocation.asc"));
const BOB: &str = include_str!(fixture!("bob.asc"));
const VERSION_6: &str = include_str!(fixture!("v6.asc"));
const VERSION_6_LOCKED: &str = include_str!(fixture!("v6_private_locked.asc"));
/// The packet of Alice's revocation follows her primary key in the file.
const ALICE_REVOKED: &str = fixture!("alice_revoked.pgp");
/// The file has the form of `gpg --export-secret-subkeys`: the packet of the primary key
/// contains the mark of GnuPG for a missing private key.
const ALICE_PRIVATE_SUBKEY: &[u8] = include_bytes!(fixture!("alice_private_subkey.pgp"));
/// A script in Python wrote the packets, and `/usr/bin/openssl dgst -sign` signed them.
/// The key is only for tests.
const CAROL: &str = include_str!(fixture!("expired.asc"));

/// The drafts and RFC 9580 contain the fingerprints of the primary keys. SHA-1 of the
/// packets with `hashlib` in Python returned the values of the subkeys.
const ALICE_KEY: &str = "EB85BB5FA33A75E15E944E63F231550C4F47E38E";
const ALICE_SUBKEY: &str = "EA02B24FFD4C1B96616D3DF24766F6B9D5F21EB6";
const BOB_KEY: &str = "D1A66E1A23B182C9980F788CFBFCC82A015E7330";
const BOB_SUBKEY: &str = "1DDCE15F09217CEE2F3B37607C2FAA4DF93C37B2";
const VERSION_6_KEY: &str = "CB186C4F0609A697E4D52DFA6C722B0C1F1E27C18A56708F6525EC27BAD9ACC9";
const VERSION_6_SUBKEY: &str = "12C83F1E706F6308FE151A417743A1F033790E93E9978488D1DB378DA9930885";
const CAROL_KEY: &str = "75114911449BA7895EC059F01728ED019E1F9199";

/// 2026-01-01 00:00:00 UTC.
const NOW: i64 = 1_767_225_600;
const DAY: i64 = 86_400;

fn show_at(source: &str, second: i64) -> Result<Report, Problem> {
    read::show(
        source.as_bytes(),
        &Clock::fixed(second),
        &Control::default(),
    )
}

fn show(source: &str) -> Report {
    show_at(source, NOW).unwrap()
}

fn cautions(report: &Report) -> Vec<&str> {
    let notes = report.parts.iter().filter_map(|part| match part {
        Part::Note(note) if note.tone == Tone::Caution => Some(note.text.as_str()),
        _ => None,
    });
    notes.collect()
}

fn tables(report: &Report) -> Vec<&Table> {
    let tables = report.parts.iter().filter_map(|part| match part {
        Part::Table(table) => Some(table),
        _ => None,
    });
    tables.collect()
}

fn rows(table: &Table) -> Vec<Vec<&str>> {
    let rows = table.rows.iter();
    rows.map(|row| row.iter().map(|cell| cell.text.as_str()).collect())
        .collect()
}

#[test]
fn a_public_key_has_its_facts_and_its_subkey() {
    let report = show(ALICE);
    let user = "Alice Lovelace <alice@openpgp.example>";
    assert_eq!(report.fact("User ID"), Some(user));
    assert_eq!(report.fact("Contains"), Some("Public key"));
    assert_eq!(report.fact("Encryption"), None);
    assert_eq!(report.fact("Created"), Some("2019-01-22 11:56:25 +00:00"));
    assert_eq!(report.fact("Expires"), Some("Never"));
    assert_eq!(report.fact("Fingerprint"), Some(ALICE_KEY));
    assert_eq!(report.fact("Key ID"), Some("F231550C4F47E38E"));
    assert_eq!(cautions(&report), Vec::<&str>::new());
    let tables = tables(&report);
    assert_eq!(tables.len(), 1);
    let created = "2019-01-22";
    assert_eq!(
        rows(tables[0]),
        [
            [
                "Key",
                "Ed25519",
                "Certify, Sign",
                created,
                "Never",
                "Valid",
                ALICE_KEY
            ],
            [
                "Subkey",
                "Curve25519",
                "Encrypt",
                created,
                "Never",
                "Valid",
                ALICE_SUBKEY
            ],
        ]
    );
}

#[test]
fn a_private_key_shows_if_it_is_encrypted() {
    let report = show(ALICE_PRIVATE);
    assert_eq!(report.fact("Contains"), Some("Private key"));
    assert_eq!(report.fact("Encryption"), Some("None"));
    assert_eq!(report.fact("Fingerprint"), Some(ALICE_KEY));
    assert_eq!(rows(tables(&report)[0])[1][6], ALICE_SUBKEY);

    let report = show(VERSION_6_LOCKED);
    assert_eq!(report.fact("Contains"), Some("Private key"));
    assert_eq!(report.fact("Encryption"), Some("With a passphrase"));
    assert_eq!(report.fact("Fingerprint"), Some(VERSION_6_KEY));
}

#[test]
fn a_file_can_contain_only_the_private_subkeys() {
    let clock = Clock::fixed(NOW);
    let report = read::show(ALICE_PRIVATE_SUBKEY, &clock, &Control::default()).unwrap();
    assert_eq!(report.fact("Fingerprint"), Some(ALICE_KEY));
    assert_eq!(report.fact("Contains"), Some("Private key of the subkeys"));
    assert_eq!(report.fact("Encryption"), Some("None"));
}

#[test]
fn a_key_of_version_6_needs_no_user_id() {
    let report = show(VERSION_6);
    assert_eq!(report.fact("User ID"), Some("None"));
    assert_eq!(report.fact("Created"), Some("2022-11-30 16:08:03 +00:00"));
    let created = "2022-11-30";
    assert_eq!(
        rows(tables(&report)[0]),
        [
            [
                "Key",
                "Ed25519",
                "Certify, Sign",
                created,
                "Never",
                "Valid",
                VERSION_6_KEY
            ],
            [
                "Subkey",
                "X25519",
                "Encrypt",
                created,
                "Never",
                "Valid",
                VERSION_6_SUBKEY
            ],
        ]
    );
}

#[test]
fn an_expired_key_has_a_caution() {
    // The key ends 365 days after 2020-01-01. An older signature has another end.
    let report = show(CAROL);
    assert_eq!(
        report.fact("User ID"),
        Some("Carol 試験 <carol@example.com>")
    );
    assert_eq!(report.fact("Expires"), Some("2020-12-31 00:00:00 +00:00"));
    assert_eq!(cautions(&report)[0], "The key expired 5 years ago.");
    let tables = tables(&report);
    assert_eq!(
        rows(tables[0]),
        [
            ["Carol 試験 <carol@example.com>", "2020-01-02", "Primary"],
            ["Carol <old@example.com>", "2020-01-01", "Revoked"],
        ]
    );
    let rows = rows(tables[1]);
    assert_eq!(
        rows[0][..6],
        [
            "Key",
            "RSA 2048",
            "Certify, Sign",
            "2020-01-01",
            "2020-12-31",
            "Expired"
        ]
    );
    assert_eq!(
        rows[1][..6],
        [
            "Subkey",
            "RSA 1024",
            "Encrypt",
            "2020-01-01",
            "Never",
            "Revoked"
        ]
    );
    assert_eq!(
        rows[2][..6],
        [
            "Subkey",
            "RSA 1024",
            "Authenticate",
            "2020-02-01",
            "2030-01-29",
            "The primary key expired"
        ]
    );
    assert_eq!(rows[0][6], CAROL_KEY);
    let tones: Vec<_> = tables[1].rows.iter().map(|row| row[5].tone).collect();
    assert_eq!(tones, [Tone::Caution; 3]);

    // One second before the end, the key is valid.
    let end = 1_609_372_800;
    let state = |second| {
        let report = show_at(CAROL, second).unwrap();
        self::rows(self::tables(&report)[1])[0][5].to_owned()
    };
    assert_eq!(state(end - 1), "Valid");
    assert_eq!(state(end), "Expired");
    let report = show_at(CAROL, end - 1).unwrap();
    assert_eq!(self::rows(self::tables(&report)[1])[2][5], "Valid");
}

#[test]
fn a_weak_part_has_a_caution() {
    let report = show(CAROL);
    let text = "RSA 1024 is not safe. Create a key with RSA 3072 or with Ed25519.";
    assert!(cautions(&report).contains(&text), "{report:?}");
}

#[test]
fn a_binary_file_shows_a_revoked_key() {
    let source = vec![PathBuf::from(ALICE_REVOKED)];
    let input = Input::new(READ).with("source", source);
    let report = testing::run(&OpenPgp, input).unwrap();
    assert_eq!(report.fact("Fingerprint"), Some(ALICE_KEY));
    assert_eq!(cautions(&report), ["The key is revoked. No reason exists."]);
    let table = rows(tables(&report)[0]);
    assert_eq!(table[0][5], "Revoked");
    assert_eq!(table[1][5], "The primary key is revoked");
}

#[test]
fn a_changed_user_id_has_no_valid_signature() {
    let bytes = std::fs::read(ALICE_REVOKED).unwrap();
    let place = bytes.windows(5).position(|part| part == b"Alice").unwrap();
    let mut changed = bytes.clone();
    changed[place] = b'B';
    let clock = Clock::fixed(NOW);
    let report = read::show(&changed, &clock, &Control::default()).unwrap();
    let user = "Blice Lovelace <alice@openpgp.example>";
    assert_eq!(report.fact("User ID"), Some(user));
    let text = "Kogu cannot verify the signature of a part. Do not trust the user ID, the use, \
                and the end of the key.";
    assert!(cautions(&report).contains(&text), "{report:?}");
}

#[test]
fn several_keys_have_one_table() {
    let report = show(&format!("Keys:\r\n{ALICE}\n{BOB}{CAROL}"));
    let tables = tables(&report);
    assert_eq!(tables.len(), 1);
    assert_eq!(tables[0].title, "3 keys");
    let rows = rows(tables[0]);
    assert_eq!(rows.len(), 7);
    let bob = "Bob Babbage <bob@openpgp.example>";
    let created = "2019-10-15";
    assert_eq!(
        rows[2],
        [
            bob,
            "Public key",
            "RSA 3072",
            "Certify, Sign",
            created,
            "Never",
            "Valid",
            BOB_KEY
        ]
    );
    assert_eq!(
        rows[3],
        [
            bob,
            "Public subkey",
            "RSA 3072",
            "Encrypt",
            created,
            "Never",
            "Valid",
            BOB_SUBKEY
        ]
    );
    assert!(
        cautions(&report).contains(&"1 key is expired."),
        "{report:?}"
    );
}

#[test]
fn a_source_without_a_key_has_a_problem() {
    for source in [
        "",
        "abc",
        "\u{feff}",
        "値",
        "-----BEGIN PGP",
        "-----BEGIN PGP MESSAGE-----\n\n-----END PGP MESSAGE-----",
    ] {
        let problem = show_at(source, NOW).unwrap_err();
        assert_eq!(
            problem.message, "The source contains no OpenPGP key.",
            "{source}"
        );
        assert_eq!(problem.field, Some("source"));
    }
    let problem = show_at(ALICE_REVOCATION, NOW).unwrap_err();
    assert_eq!(
        problem.message,
        "The block contains a signature, and no key."
    );
    let binary = [0x99, 0x01, 0x0d, 0x04, 0xff];
    let result = read::show(&binary, &Clock::fixed(NOW), &Control::default());
    assert!(result.is_err());
}

#[test]
fn a_damaged_block_has_its_place() {
    let start = "text\n".len();
    let source = format!("text\n{}", &ALICE[..ALICE.len() - 40]);
    let problem = show_at(&source, NOW).unwrap_err();
    assert_eq!(problem.message, "The block has no end line.");
    assert_eq!(problem.place.map(|range| range.start), Some(start));

    let source = format!("text\n{}", ALICE.replacen("b7O1", "b7??", 1));
    let problem = show_at(&source, NOW).unwrap_err();
    assert_eq!(problem.message, "The OpenPGP key is damaged.");
    assert_eq!(problem.place.map(|range| range.start), Some(start));

    // A valid key and a damaged key show the valid one.
    let report = show(&format!("{BOB}{source}"));
    assert_eq!(report.fact("Fingerprint"), Some(BOB_KEY));
    assert_eq!(cautions(&report), ["1 block contains no readable key."]);
}

fn create(kind: &'static str, expires: &'static str, passphrase: &str) -> Report {
    let input = Input::new(CREATE)
        .with("name", " Alice 試験 ")
        .with("email", "alice@example.com")
        .with_choice("kind", kind)
        .with_choice("expires", expires)
        .with("passphrase", passphrase);
    testing::run(&OpenPgp, input).unwrap()
}

/// Returns the content of the two texts, and tells if each text is secret.
fn texts(report: &Report) -> [(&str, bool); 2] {
    let texts: Vec<_> = report
        .parts
        .iter()
        .filter_map(|part| match part {
            Part::Text(text) => Some((text.content.as_str(), text.is_secret)),
            _ => None,
        })
        .collect();
    texts.try_into().unwrap()
}

#[test]
fn a_new_key_is_readable() {
    let report = create("curve25519", "2-years", "");
    let names = report.parts.iter().filter_map(|part| match part {
        Part::Text(text) => Some(text.save_name()),
        _ => None,
    });
    let names: Vec<_> = names.collect();
    assert_eq!(names, ["openpgp-private-key.asc", "openpgp-public-key.asc"]);
    let [(private, true), (public, false)] = texts(&report) else {
        panic!("only the private key must be secret");
    };
    assert!(private.starts_with("-----BEGIN PGP PRIVATE KEY BLOCK-----\n"));
    assert!(public.starts_with("-----BEGIN PGP PUBLIC KEY BLOCK-----\n"));
    for (source, contains) in [(private, "Private key"), (public, "Public key")] {
        let now = Clock::system().second();
        let shown = show_at(source, now).unwrap();
        assert_eq!(
            shown.fact("User ID"),
            Some("Alice 試験 <alice@example.com>")
        );
        assert_eq!(shown.fact("Contains"), Some(contains));
        assert_eq!(shown.fact("Fingerprint"), report.fact("Fingerprint"));
        assert_eq!(shown.fact("Key ID"), report.fact("Key ID"));
        assert_eq!(cautions(&shown), Vec::<&str>::new());
        let table = rows(tables(&shown)[0]);
        assert_eq!(table[0][1..3], ["Ed25519", "Certify, Sign"]);
        assert_eq!(table[1][1..3], ["Curve25519", "Encrypt"]);
        assert_eq!(table[1][5], "Valid");

        // The key and the subkey end after 730 days.
        let shown = show_at(source, now + 729 * DAY).unwrap();
        assert_eq!(rows(tables(&shown)[0])[1][5], "Valid");
        let shown = show_at(source, now + 730 * DAY).unwrap();
        assert_eq!(rows(tables(&shown)[0])[0][5], "Expired");
        assert_eq!(rows(tables(&shown)[0])[1][5], "Expired");
    }
}

#[test]
fn a_new_key_can_have_no_end_and_a_passphrase() {
    let report = create("curve25519", "never", "kogu-test");
    assert_eq!(report.fact("Expires"), Some("Never"));
    assert_eq!(report.fact("Encryption"), Some("With a passphrase"));
    let shown = show(texts(&report)[0].0);
    assert_eq!(shown.fact("Expires"), Some("Never"));
    assert_eq!(shown.fact("Encryption"), Some("With a passphrase"));
    assert_eq!(cautions(&shown), Vec::<&str>::new());
}

#[test]
fn a_new_rsa_key_has_the_chosen_length() {
    let report = create("rsa-3072", "1-year", "");
    let shown = show_at(texts(&report)[1].0, Clock::system().second()).unwrap();
    let table = rows(tables(&shown)[0]);
    assert_eq!(table[0][1..3], ["RSA 3072", "Certify, Sign"]);
    assert_eq!(table[1][1..3], ["RSA 3072", "Encrypt"]);
}

#[test]
fn a_wrong_name_or_address_has_a_problem() {
    let run = |name: &str, email: &str| {
        let input = Input::new(CREATE).with("name", name).with("email", email);
        testing::run(&OpenPgp, input).unwrap_err()
    };
    for name in ["Alice <a>", "Alice\nBob", " "] {
        assert_eq!(run(name, "alice@example.com").field, Some("name"), "{name}");
    }
    for email in [
        "alice",
        "@example.com",
        "alice@",
        "a b@example.com",
        "<a@example.com>",
        "a@b@c",
        "a@b\n",
    ] {
        assert_eq!(run("Alice", email).field, Some("email"), "{email}");
    }
}

#[test]
fn a_canceled_creation_stops() {
    let control = Control::default();
    control.cancel();
    let input = Input::new(CREATE)
        .with("name", "Alice")
        .with("email", "alice@example.com")
        .with_choice("kind", "rsa-4096");
    let problem = OpenPgp.run(&input, &control).unwrap_err();
    assert!(problem.is_canceled());
}

#[test]
fn a_start_line_of_a_key_is_certain() {
    let texts = [
        (
            ALICE,
            "OpenPGP public key, Alice Lovelace <alice@openpgp.example>",
        ),
        (
            ALICE_PRIVATE,
            "OpenPGP private key, Alice Lovelace <alice@openpgp.example>",
        ),
        (VERSION_6, "OpenPGP public key"),
        (
            "-----BEGIN PGP PUBLIC KEY BLOCK-----\n",
            "Damaged OpenPGP key",
        ),
    ];
    for (text, description) in texts {
        let found = OpenPgp.recognize(Clip::Text(text)).unwrap();
        assert_eq!(found.confidence, Confidence::Certain);
        assert_eq!(found.description, description);
        assert_eq!(found.input.mode(), READ);
        assert_eq!(found.input.text("source"), text);
        assert!(OpenPgp.receive(&text.into()).is_some());
    }
    for text in [
        "",
        "-----BEGIN PRIVATE KEY-----",
        "-----BEGIN PGP MESSAGE-----",
        "PGP",
    ] {
        assert_eq!(OpenPgp.recognize(Clip::Text(text)), None, "{text}");
        assert_eq!(OpenPgp.receive(&text.into()), None);
    }
}

#[test]
fn a_file_with_a_key_is_certain() {
    for name in [fixture!("alice.asc"), ALICE_REVOKED] {
        let paths = [PathBuf::from(name)];
        let found = OpenPgp.recognize(Clip::Paths(&paths)).unwrap();
        assert_eq!(found.confidence, Confidence::Certain);
        let description = "OpenPGP public key, Alice Lovelace <alice@openpgp.example>";
        assert_eq!(found.description, description);
        assert_eq!(found.input.paths("source"), paths);
    }
    let paths = [PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/Cargo.toml"
    ))];
    assert_eq!(OpenPgp.recognize(Clip::Paths(&paths)), None);
}

#[test]
fn a_file_without_its_content_has_only_a_name() {
    let by_name = |name: &str| recognize::describe_file(Path::new(name), Start::CloudOnly);
    let expected = Some((Confidence::Possible, "OpenPGP file".to_owned()));
    assert_eq!(by_name("/a/keys.GPG"), expected);
    assert_eq!(by_name("/a/server.key"), None);
    assert_eq!(by_name("/a/gpg"), None);
}
