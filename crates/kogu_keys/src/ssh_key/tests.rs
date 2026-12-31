use std::{
    fs,
    path::{Path, PathBuf},
};

use kogu_tool::{Clip, Confidence, Input, Part, Problem, Report, Start, Tone, Tool as _, testing};

use super::*;

// `/usr/bin/ssh-keygen` (OpenSSH 10.5p1) created all files except `id_dsa.pub`, which
// contains the numbers of a key from `/usr/bin/openssl dsaparam`. The keys are only for
// tests.
macro_rules! fixture {
    ($name:literal) => {
        include_str!(concat!("../../fixtures/ssh/", $name))
    };
}

const ED25519: &str = fixture!("id_ed25519.pub");
const ED25519_PRIVATE: &str = fixture!("id_ed25519");
const ENCRYPTED: &str = fixture!("id_ed25519_encrypted");
/// The passphrase of the encrypted key.
const PASSWORD: &str = "kogu-test";
/// `ssh-keygen -l -E sha256` and `ssh-keygen -l -E md5` printed the values.
const ED25519_SHA256: &str = "SHA256:Uvr/REbG3Q2hxmfIFrgK6jUhN+vBGRh2xstq+fIkO6s";
const ED25519_MD5: &str = "MD5:16:61:76:9c:0a:7c:d1:88:8d:cb:1e:10:e4:24:2c:72";
const RSA_SHA256: &str = "SHA256:NmAnyZhGzwp4v4kuNqzXD8z4Mh9gU3XU24pRxbc3gy0";

fn read(source: &str) -> Report {
    testing::run(&SshKey, Input::new(READ).with("source", source)).unwrap()
}

fn problem(input: Input) -> Problem {
    testing::run(&SshKey, input).unwrap_err()
}

fn notes(report: &Report) -> Vec<(Tone, &str)> {
    let notes = report.parts.iter().filter_map(|part| match part {
        Part::Note(note) => Some((note.tone, note.text.as_str())),
        _ => None,
    });
    notes.collect()
}

/// Returns the titles and the rows of the only table.
fn table(report: &Report) -> (Vec<&str>, Vec<Vec<&str>>) {
    let table = report.parts.iter().find_map(|part| match part {
        Part::Table(table) => Some(table),
        _ => None,
    });
    let table = table.unwrap();
    let titles = table.columns.iter().map(|column| column.title.as_str());
    let rows = table.rows.iter();
    let rows = rows.map(|row| row.iter().map(|cell| cell.text.as_str()).collect());
    (titles.collect(), rows.collect())
}

fn create(kind: &'static str, passphrase: &str) -> Report {
    let input = Input::new(CREATE)
        .with_choice("kind", kind)
        .with("comment", " alice@example.com ")
        .with("passphrase", passphrase);
    testing::run(&SshKey, input).unwrap()
}

#[test]
fn a_new_key_is_readable() {
    for (kind, name, length, file_name) in [
        ("ed25519", "Ed25519", "256 bits", "id_ed25519"),
        ("ecdsa-p256", "ECDSA P-256", "256 bits", "id_ecdsa"),
        ("ecdsa-p384", "ECDSA P-384", "384 bits", "id_ecdsa"),
    ] {
        let report = create(kind, "");
        let texts: Vec<_> = report
            .parts
            .iter()
            .filter_map(|part| match part {
                Part::Text(text) => Some(text),
                _ => None,
            })
            .collect();
        let [private, public] = texts[..] else {
            panic!("{report:?}");
        };
        assert!(private.is_secret && !public.is_secret);
        assert_eq!(private.save_name(), file_name);
        assert_eq!(public.save_name(), format!("{file_name}.pub"));
        assert!(!format!("{report:?}").contains(&private.content));
        assert_eq!(public.content.lines().count(), 1);
        assert!(public.content.trim_end().ends_with(" alice@example.com"));
        for content in [&private.content, &public.content] {
            let copy = read(content);
            assert_eq!(copy.fact("Type"), Some(name));
            assert_eq!(copy.fact("Length"), Some(length));
            assert_eq!(copy.fact("Comment"), Some("alice@example.com"));
            for fingerprint in ["SHA-256 fingerprint", "MD5 fingerprint"] {
                assert_eq!(copy.fact(fingerprint), report.fact(fingerprint));
            }
        }
        let advice = notes(&report)[0].1;
        assert!(advice.contains(&format!("chmod 600 ~/.ssh/{file_name}")));
    }
}

#[test]
fn a_new_rsa_key_has_3072_bits() {
    let report = create("rsa-3072", "");
    let copy = read(report.first_text());
    assert_eq!(copy.fact("Type"), Some("RSA"));
    assert_eq!(copy.fact("Length"), Some("3072 bits"));
}

#[test]
fn a_new_key_can_have_a_passphrase() {
    let report = create("ed25519", PASSWORD);
    let private = report.first_text();
    let copy = read(private);
    assert_eq!(copy.fact("Encryption"), Some("aes256-ctr"));
    assert_eq!(copy.fact("Comment"), None);
    let input = Input::new(READ)
        .with("source", private)
        .with("passphrase", PASSWORD);
    let copy = testing::run(&SshKey, input).unwrap();
    assert_eq!(copy.fact("Comment"), Some("alice@example.com"));
}

#[test]
fn a_comment_has_one_line() {
    let input = Input::new(CREATE).with("comment", "a\nssh-ed25519 AAAA");
    assert_eq!(problem(input).field, Some("comment"));
}

#[test]
fn a_public_key_shows_its_fingerprints() {
    for source in [ED25519.to_owned(), format!("\u{feff}\r\n  {ED25519}\r\n")] {
        let report = read(&source);
        assert_eq!(report.fact("Type"), Some("Ed25519"));
        assert_eq!(report.fact("Length"), Some("256 bits"));
        assert_eq!(report.fact("Comment"), Some("Test key of Kogu"));
        assert_eq!(report.fact("Contains"), Some("Public key"));
        assert_eq!(report.fact("Encryption"), None);
        assert_eq!(report.fact("SHA-256 fingerprint"), Some(ED25519_SHA256));
        assert_eq!(report.fact("MD5 fingerprint"), Some(ED25519_MD5));
        assert!(notes(&report).is_empty());
    }
}

#[test]
fn all_types_have_the_fingerprint_of_ssh_keygen() {
    let keys = [
        (fixture!("id_rsa.pub"), "RSA", "2048 bits", RSA_SHA256),
        (
            fixture!("id_rsa-cert.pub"),
            "RSA certificate",
            "2048 bits",
            RSA_SHA256,
        ),
        (
            fixture!("ec256.pub"),
            "ECDSA P-256",
            "256 bits",
            "SHA256:hHr4736HLB8UBTP+9pbUIx+FmJLUcpiJRa3yi5wPfxk",
        ),
        (
            fixture!("ec384.pub"),
            "ECDSA P-384",
            "384 bits",
            "SHA256:vusHlPAjAUlLKnHGOVCQ8dOJL6aVPZEdbHyziNH4HXQ",
        ),
        (
            fixture!("ec521.pub"),
            "ECDSA P-521",
            "521 bits",
            "SHA256:MiaRbmV2MXcO1cus4UzugEfpoDMygxVNNBG3w0t/VkY",
        ),
        (
            fixture!("id_rsa_pem"),
            "RSA",
            "2048 bits",
            "SHA256:bB3G3aVBarb320Oh4ze2Jawd/Y48QQcQZ844nGdKRZI",
        ),
        (fixture!("id_rsa"), "RSA", "2048 bits", RSA_SHA256),
        (
            fixture!("id_ecdsa"),
            "ECDSA P-256",
            "256 bits",
            "SHA256:hHr4736HLB8UBTP+9pbUIx+FmJLUcpiJRa3yi5wPfxk",
        ),
    ];
    for (source, name, length, fingerprint) in keys {
        let report = read(source);
        assert_eq!(report.fact("Type"), Some(name));
        assert_eq!(report.fact("Length"), Some(length), "{name}");
        assert_eq!(report.fact("SHA-256 fingerprint"), Some(fingerprint));
        assert!(notes(&report).is_empty(), "{name}");
    }
}

#[test]
fn a_private_key_does_not_appear_in_the_result() {
    let report = read(ED25519_PRIVATE);
    assert_eq!(report.fact("Contains"), Some("Private key"));
    assert_eq!(report.fact("Encryption"), Some("None"));
    assert_eq!(report.fact("Comment"), Some("Test key of Kogu"));
    assert_eq!(report.fact("SHA-256 fingerprint"), Some(ED25519_SHA256));
    let lines: Vec<_> = ED25519_PRIVATE.lines().collect();
    let output = format!("{:?}", report.parts);
    assert!(!output.contains(lines[3]));
}

/// `ssh-keygen -l -f` printed the fingerprint.
#[test]
fn an_encrypted_key_shows_its_public_part() {
    let report = read(ENCRYPTED);
    let expected = "SHA256:WOYKenmByghq4F7zn4NuhMI5Te/MW21G0MoQDCxMmtQ";
    assert_eq!(report.fact("SHA-256 fingerprint"), Some(expected));
    assert_eq!(report.fact("Encryption"), Some("aes256-ctr"));
    assert_eq!(report.fact("Comment"), None);
    assert!(notes(&report)[0].1.contains("passphrase"));

    let input = |passphrase: &str| {
        Input::new(READ)
            .with("source", ENCRYPTED)
            .with("passphrase", passphrase)
    };
    let report = testing::run(&SshKey, input(PASSWORD)).unwrap();
    assert_eq!(report.fact("Comment"), Some("Test key of Kogu"));
    assert_eq!(report.fact("Encryption"), Some("aes256-ctr"));
    let (tone, text) = notes(&report)[0];
    assert_eq!((tone, text), (Tone::Good, "The passphrase is correct."));
    let problem = problem(input("wrong"));
    assert_eq!(problem.message, "The passphrase of the key is wrong.");
    assert_eq!(problem.field, Some("passphrase"));
}

#[test]
fn weak_keys_have_a_warning() {
    let report = read(fixture!("rsa1024.pub"));
    let (tone, text) = notes(&report)[0];
    assert_eq!(tone, Tone::Caution);
    assert!(text.contains("1024 bits"), "{text}");
    let report = read(fixture!("id_dsa.pub"));
    let (tone, text) = notes(&report)[0];
    assert_eq!(tone, Tone::Caution);
    assert!(text.contains("DSA"), "{text}");
    assert_eq!(report.fact("Length"), Some("1024 bits"));
    // `hashlib` of Python calculated the value from the Base64 part.
    let expected = "MD5:b7:c2:35:bf:59:40:f5:4b:2e:a2:42:6f:2c:36:24:4d";
    assert_eq!(report.fact("MD5 fingerprint"), Some(expected));
}

#[test]
fn authorized_keys_become_a_table() {
    let report = read(fixture!("authorized_keys"));
    let (titles, rows) = table(&report);
    assert_eq!(
        titles,
        [
            "Line",
            "Type",
            "Length",
            "Options",
            "Comment",
            "SHA-256 fingerprint"
        ]
    );
    let owners: Vec<_> = rows.iter().map(|row| (row[0], row[1], row[4])).collect();
    assert_eq!(
        owners,
        [
            ("2", "Ed25519", "Test key of Kogu"),
            ("4", "ECDSA P-256", "p256@example.com"),
            ("5", "RSA", "old@example.com"),
            ("6", "DSA", "dsa@example.com"),
        ]
    );
    assert_eq!(rows[0][5], ED25519_SHA256);
    assert_eq!(rows[1][3], "restrict,command=\"/usr/bin/uptime, now\"");
    assert_eq!(rows[2][3], "from=\"192.0.2.*\"");
    let notes = notes(&report);
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes[0].1.starts_with("2 keys are weak"), "{notes:?}");
    assert_eq!(notes[1].1, "Line 7 contains no readable key.");
    assert!(notes.iter().all(|(tone, _)| *tone == Tone::Caution));
}

#[test]
fn known_hosts_show_their_hosts() {
    let report = read(fixture!("known_hosts"));
    let (titles, rows) = table(&report);
    let expected = ["Line", "Type", "Length", "Hosts", "SHA-256 fingerprint"];
    assert_eq!(titles, expected);
    let hosts: Vec<_> = rows.iter().map(|row| row[3]).collect();
    let expected = [
        "example.com,192.0.2.7",
        "[git.example.com]:2222",
        "@revoked *.example.com",
    ];
    assert_eq!(hosts, expected);
    let report = read(fixture!("known_hosts_hashed"));
    let (_, rows) = table(&report);
    assert_eq!(rows[0][3], "Hidden by a hash");
    assert_eq!(rows.len(), 4);
    let one = fixture!("known_hosts").lines().next().unwrap();
    let report = read(one);
    assert_eq!(report.fact("Hosts"), Some("example.com,192.0.2.7"));
}

#[test]
fn an_option_without_a_comment_is_no_host() {
    let words: Vec<_> = ED25519.split(' ').take(2).collect();
    let report = read(&format!("restrict {}", words.join(" ")));
    assert_eq!(report.fact("Options"), Some("restrict"));
    assert_eq!(report.fact("Hosts"), None);
    let report = read(&format!("ssh-gate.example.com\t{}", words.join("\t")));
    assert_eq!(report.fact("Hosts"), Some("ssh-gate.example.com"));
}

#[test]
fn a_source_without_a_key_has_a_reason() {
    let problem = |source: &str| problem(Input::new(READ).with("source", source));
    let text = problem("Kogu");
    assert_eq!(text.message, "The source contains no SSH key.");
    assert_eq!(text.field, Some("source"));
    let damaged = problem("# a\nssh-ed25519 AAAA");
    assert_eq!(damaged.message, "The SSH key is damaged.");
    assert_eq!(damaged.place, Some(4..20));
    let block = "-----BEGIN OPENSSH PRIVATE KEY-----\nAAAA\n-----END OPENSSH PRIVATE KEY-----";
    assert_eq!(problem(block).message, "The SSH key is damaged.");
    assert_eq!(problem(block).place, Some(0..block.len()));
    let curve = problem(include_str!("../../fixtures/rsa/elliptic-curve.pem"));
    assert!(curve.message.contains("PRIVATE KEY"), "{curve:?}");
    assert!(curve.hint.contains("ssh-keygen -p"), "{curve:?}");
    let old = problem("---- BEGIN SSH2 PUBLIC KEY ----\nAAAA\n---- END SSH2 PUBLIC KEY ----");
    assert!(old.hint.contains("ssh-keygen -i"), "{old:?}");
}

#[test]
fn the_start_page_knows_ssh_keys() {
    let recognize = |text: &str| {
        let found = SshKey.recognize(Clip::Text(text.trim()))?;
        assert_eq!(found.input.mode(), READ);
        Some((found.confidence, found.description))
    };
    let certain = |text: &str| {
        let (confidence, description) = recognize(text).unwrap();
        assert_eq!(confidence, Confidence::Certain, "{description}");
        description
    };
    assert_eq!(certain(ED25519), "Ed25519 public key, Test key of Kogu");
    assert_eq!(certain(fixture!("id_rsa.pub")), "RSA public key");
    let ecdsa = "ECDSA P-256 public key, p256@example.com";
    assert_eq!(certain(fixture!("ec256.pub")), ecdsa);
    assert_eq!(
        certain(ED25519_PRIVATE),
        "Ed25519 private key, Test key of Kogu"
    );
    assert_eq!(certain(ENCRYPTED), "Encrypted Ed25519 private key");
    let two = format!("{ED25519}{}", fixture!("ec256.pub"));
    assert_eq!(certain(&two), "2 SSH keys");
    let damaged = recognize("ssh-ed25519 AAAA").unwrap();
    assert_eq!(damaged.0, Confidence::Likely);
    assert_eq!(recognize("ssh-ed25519 is a type of key"), None);
    assert_eq!(recognize("Kogu"), None);
}

#[test]
fn the_start_page_knows_the_files_of_openssh() {
    let folder = tempfile::tempdir().unwrap();
    let recognize = |name: &str, content: &str| {
        let path: PathBuf = folder.path().join(name);
        fs::write(&path, content).unwrap();
        let found = SshKey.recognize(Clip::Paths(&[path]))?;
        Some(found.description)
    };
    let hosts = recognize("known_hosts", fixture!("known_hosts"));
    assert_eq!(hosts.as_deref(), Some("3 SSH keys"));
    let key = recognize("server", ENCRYPTED);
    assert_eq!(key.as_deref(), Some("Encrypted Ed25519 private key"));
    let key = recognize("id_ed25519.pub", ED25519);
    let expected = "Ed25519 public key, Test key of Kogu";
    assert_eq!(key.as_deref(), Some(expected));
    assert_eq!(recognize("notes.txt", ED25519), None);
    assert_eq!(recognize("empty.pub", ""), None);
    let by_name = |name: &str| recognize::describe_file(Path::new(name), Start::CloudOnly);
    let expected = Some((Confidence::Likely, "SSH key file".to_owned()));
    assert_eq!(by_name("/a/id_ed25519.pub"), expected);
    assert_eq!(by_name("/a/known_hosts"), expected);
    assert_eq!(by_name("/a/server"), None);
}

#[test]
fn many_blocks_do_not_stop_the_tool() {
    // The text has 1 MB. A block has two lines, and another line follows it.
    let block = "-----BEGIN A-----\n-----END A-----\n\n";
    let amount = 1_000_000 / block.len();
    let source = format!("{}{ED25519_PRIVATE}", block.repeat(amount));
    let start = std::time::Instant::now();
    let found = entry::find(&source, "", &Control::default()).unwrap();
    assert!(start.elapsed().as_secs() < 5);
    assert_eq!(found.damaged.len(), amount);
    let last = &source[found.damaged[amount - 1].1.clone()];
    assert_eq!(last, "-----BEGIN A-----\n-----END A-----");
    assert_eq!(found.damaged[1].0, 4);
    assert_eq!(found.damaged[amount - 1].0, 3 * (amount - 1) + 1);
    assert_eq!(found.entries[0].line, 3 * amount + 1);
}
