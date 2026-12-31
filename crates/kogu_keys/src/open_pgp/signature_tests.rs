//! Tests with keys that `rPGP` signs in special ways. The keys exist only during a test.

use std::num::NonZero;

use kogu_tool::{Control, Part, Report, Table, Tone};
use pgp::{
    composed::{
        ArmorOptions, Deserializable as _, KeyType, SignedKeyDetails, SignedPublicKey,
        SignedSecretKey, SignedSecretSubKey,
    },
    packet::{
        KeyFlags, PublicKey, PublicSubkey, SecretKey, SecretSubkey, Signature, SignatureConfig,
        SignatureType, Subpacket, SubpacketData, UserId,
    },
    types::{
        ExpirationDuration, KeyDetails as _, KeyVersion, Password, SignedUser, Tag, Timestamp,
    },
};
use rand::rngs::StdRng;

use super::read;
use crate::{clock::Clock, random};

/// 2026-01-01 00:00:00 UTC.
const NOW: u32 = 1_767_225_600;
const DAY: u32 = 86_400;
/// The time of all new keys.
const START: u32 = NOW - 100 * DAY;

fn generator() -> StdRng {
    random::generator().unwrap()
}

fn show(source: &str) -> Report {
    let clock = Clock::fixed(NOW.into());
    read::show(source.as_bytes(), &clock, &Control::default()).unwrap()
}

fn cautions(report: &Report) -> Vec<&str> {
    let notes = report.parts.iter().filter_map(|part| match part {
        Part::Note(note) if note.tone == Tone::Caution => Some(note.text.as_str()),
        _ => None,
    });
    notes.collect()
}

/// Returns the column of the last table.
fn column<'a>(report: &'a Report, title: &str) -> Option<Vec<&'a str>> {
    let tables = report.parts.iter().rev().find_map(|part| match part {
        Part::Table(table) => Some(table),
        _ => None,
    });
    let table: &Table = tables.unwrap();
    let mut titles = table.columns.iter();
    let index = titles.position(|column| column.title == title)?;
    let rows = table.rows.iter();
    Some(rows.map(|row| row[index].text.as_str()).collect())
}

fn primary() -> SecretKey {
    let kind = KeyType::Ed25519Legacy;
    let (public, secret) = kind.generate(&mut generator()).unwrap();
    let time = Timestamp::from_secs(START);
    let public = PublicKey::new(KeyVersion::V4, kind.to_alg(), time, None, public).unwrap();
    SecretKey::new(public, secret).unwrap()
}

fn subkey() -> SecretSubkey {
    let kind = KeyType::Ed25519Legacy;
    let (public, secret) = kind.generate(&mut generator()).unwrap();
    let time = Timestamp::from_secs(START);
    let public = PublicSubkey::new(KeyVersion::V4, kind.to_alg(), time, None, public).unwrap();
    SecretSubkey::new(public, secret).unwrap()
}

/// Prepares a signature with a time and with the days until the end of the key. No days
/// mean that the signature contains no end.
fn config(key: &SecretKey, kind: SignatureType, time: u32, days: u32) -> SignatureConfig {
    let mut flags = KeyFlags::default();
    flags.set_certify(true);
    let mut data = vec![
        SubpacketData::IssuerFingerprint(key.fingerprint()),
        SubpacketData::SignatureCreationTime(Timestamp::from_secs(time)),
        SubpacketData::KeyFlags(flags),
    ];
    let days = NonZero::new(days).map(ExpirationDuration::from_days);
    data.extend(days.map(SubpacketData::KeyExpirationTime));
    let mut config = SignatureConfig::from_key(&mut generator(), key, kind).unwrap();
    let packets = data.into_iter().map(Subpacket::regular);
    config.hashed_subpackets = packets.collect::<Result<_, _>>().unwrap();
    config
}

fn direct(key: &SecretKey, time: u32, days: u32) -> Signature {
    let config = config(key, SignatureType::Key, time, days);
    let result = config.sign_key(key, &Password::empty(), key.public_key());
    result.unwrap()
}

fn user(key: &SecretKey, name: &str, time: u32, days: u32) -> SignedUser {
    let user = UserId::from_str(Default::default(), name).unwrap();
    let config = config(key, SignatureType::CertPositive, time, days);
    let password = Password::empty();
    let result = config.sign_certification(key, key.public_key(), &password, Tag::UserId, &user);
    SignedUser::new(user, vec![result.unwrap()])
}

/// Returns a subkey for signatures. `back` is the signature of the subkey.
fn signing_subkey(
    key: &SecretKey,
    subkey: SecretSubkey,
    back: Option<Signature>,
) -> SignedSecretSubKey {
    let mut flags = KeyFlags::default();
    flags.set_sign(true);
    let password = Password::empty();
    let mut generator = generator();
    let public = key.public_key();
    let binding = subkey.sign(&mut generator, key, public, &password, flags, back);
    SignedSecretSubKey::new(subkey, vec![binding.unwrap()])
}

fn complete(
    key: SecretKey,
    direct: Vec<Signature>,
    users: Vec<SignedUser>,
    subkeys: Vec<SignedSecretSubKey>,
) -> SignedSecretKey {
    let details = SignedKeyDetails::new(Vec::new(), direct, users, Vec::new());
    SignedSecretKey::new(key, details, Vec::new(), subkeys)
}

fn private_text(key: &SignedSecretKey) -> String {
    key.to_armored_string(ArmorOptions::default()).unwrap()
}

fn public_text(key: &SignedSecretKey) -> String {
    let key: SignedPublicKey = key.to_public_key();
    key.to_armored_string(ArmorOptions::default()).unwrap()
}

/// RFC 9580, 5.2.1.8 and 10.1.5: a subkey for signatures needs a signature with the type
/// 0x19 from the subkey. `verify_bindings` of `rPGP` applies the rule.
#[test]
fn a_subkey_for_signatures_confirms_its_primary_key() {
    let password = Password::empty();
    let back = |signer: &SecretSubkey, key: &SecretKey| {
        let result = signer.sign_primary_key_binding(&mut generator(), key.public_key(), &password);
        result.unwrap()
    };
    let key = primary();
    let correct = subkey();
    let other = subkey();
    let of_other_subkey = back(&other, &key);
    let of_other_key = back(&correct, &primary());
    let of_subkey = back(&correct, &key);
    for (back, is_correct) in [
        (Some(of_subkey), true),
        (None, false),
        (Some(of_other_subkey), false),
        (Some(of_other_key), false),
    ] {
        let subkey = signing_subkey(&key, correct.clone(), back);
        let users = vec![user(&key, "Dave <dave@example.com>", START, 0)];
        let complete = complete(key.clone(), Vec::new(), users, vec![subkey]);
        assert_eq!(complete.verify_bindings().is_ok(), is_correct);
        for text in [private_text(&complete), public_text(&complete)] {
            let report = show(&text);
            let expected = if is_correct { "Valid" } else { "Unverified" };
            assert_eq!(column(&report, "State").unwrap(), ["Valid", expected]);
            let expected: &[&str] = if is_correct {
                &[]
            } else {
                &[
                    "A subkey for signatures does not confirm that it belongs to the key. Do not trust its signatures.",
                ]
            };
            assert_eq!(cautions(&report), expected);
        }
    }
}

/// `alice_private.asc` has a primary key and a subkey without a passphrase.
#[test]
fn a_passphrase_can_protect_only_a_part() {
    let source = include_str!("../../fixtures/open_pgp/alice_private.asc");
    let (alice, _) = SignedSecretKey::from_string(source).unwrap();
    let password = Password::from("kogu-test");
    let mut only_subkey = alice.clone();
    let subkey = &mut only_subkey.secret_subkeys[0].key;
    subkey.set_password(&mut generator(), &password).unwrap();
    let mut only_primary = alice.clone();
    let primary = &mut only_primary.primary_key;
    primary.set_password(&mut generator(), &password).unwrap();
    let mut both = only_subkey.clone();
    both.primary_key = only_primary.primary_key.clone();

    let first = "The primary key has no passphrase, although another part has one. Whoever has the file can use the primary key.";
    let second = "A subkey has no passphrase, although another part has one. Whoever has the file can use the subkey.";
    let (open, locked) = ("None", "With a passphrase");
    for (key, states, text) in [
        (&only_subkey, [open, locked], first),
        (&only_primary, [locked, open], second),
    ] {
        let report = show(&private_text(key));
        assert_eq!(report.fact("Encryption"), Some("Only a part"));
        assert_eq!(column(&report, "Encryption").unwrap(), states);
        assert_eq!(cautions(&report), [text]);
        // A table of several keys also shows the parts.
        let public = include_str!("../../fixtures/open_pgp/bob.asc");
        let report = show(&format!("{}{public}", private_text(key)));
        let states = [states[0], states[1], "", ""];
        assert_eq!(column(&report, "Encryption").unwrap(), states);
        assert_eq!(cautions(&report), [text]);
    }
    for (key, state) in [(&alice, open), (&both, locked)] {
        let report = show(&private_text(key));
        assert_eq!(report.fact("Encryption"), Some(state));
        assert_eq!(column(&report, "Encryption"), None);
        assert_eq!(cautions(&report), Vec::<&str>::new());
    }
}

/// RFC 9580, 5.2.3.10: the newest signature of the owner decides.
#[test]
fn the_newest_signature_contains_the_end() {
    let key = primary();
    let day = |day: u32| START + day * DAY;
    // 2025-09-23 is 100 days before 2026-01-01, as `date -v-100d` shows.
    let text =
        |end: Option<&str>| end.map_or("Never".to_owned(), |end| format!("{end} 00:00:00 +00:00"));
    for (direct_signature, users, end) in [
        // A newer signature without an end removes the old end.
        (Some((1, 50)), vec![(2, 0)], None),
        (Some((2, 0)), vec![(1, 50)], None),
        (Some((1, 50)), vec![(2, 200)], Some("2026-04-11")),
        (Some((2, 200)), vec![(1, 50)], Some("2026-04-11")),
        // The newest signature belongs to any user ID.
        (None, vec![(1, 50), (2, 200)], Some("2026-04-11")),
        (None, vec![(2, 200), (1, 50)], Some("2026-04-11")),
        // Two signatures of the same second do not hide an end.
        (Some((1, 0)), vec![(1, 200)], Some("2026-04-11")),
        (Some((1, 200)), vec![(1, 0)], Some("2026-04-11")),
    ] {
        let direct: Vec<_> = direct_signature
            .iter()
            .map(|(time, days)| direct(&key, day(*time), *days))
            .collect();
        let users: Vec<_> = users
            .iter()
            .enumerate()
            .map(|(index, (time, days))| user(&key, &format!("User {index}"), day(*time), *days))
            .collect();
        let key = complete(key.clone(), direct, users, Vec::new());
        assert!(key.verify_bindings().is_ok());
        let report = show(&public_text(&key));
        assert_eq!(report.fact("Expires"), Some(text(end).as_str()));
    }
}

/// RFC 9580, 5.2.3.10: the direct signature contains the properties of a key of version 6.
#[test]
fn a_user_id_does_not_change_the_end_of_a_key_of_version_6() {
    let kind = KeyType::Ed25519;
    let (public, secret) = kind.generate(&mut generator()).unwrap();
    let time = Timestamp::from_secs(START);
    let public = PublicKey::new(KeyVersion::V6, kind.to_alg(), time, None, public).unwrap();
    let key = SecretKey::new(public, secret).unwrap();
    let direct = direct(&key, START, 200);
    let user = user(&key, "Dave", START + DAY, 0);
    let key = complete(key, vec![direct], vec![user], Vec::new());
    let report = show(&public_text(&key));
    assert_eq!(report.fact("Expires"), Some("2026-04-11 00:00:00 +00:00"));
}

#[test]
fn the_debug_output_contains_no_private_key() {
    let source = include_str!("../../fixtures/open_pgp/alice_private.asc");
    let found = read::find(source.as_bytes(), &Control::default()).unwrap();
    // The packet contains the private number after the public point. The number starts with
    // the bytes 57 05 E5 BA, as `xxd` shows.
    let output = format!("{found:?}");
    assert_eq!(output, "Found { keys: 1, damaged: 0 }");
    assert!(!output.contains("5705e5ba") && !output.contains("87, 5, 229, 186"));
    for block in crate::pem::blocks(source) {
        assert!(!format!("{block:?}").contains("lFgEXEcE6R"), "{block:?}");
    }
}
