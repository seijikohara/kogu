use kogu_tool::{Clip, Confidence, Input, Part, Report, Tone, Tool as _, Trigger, testing};

use super::*;
use crate::bytes;

fn check(password: &str, hash: &str) -> Report {
    let input = Input::new(CHECK)
        .with("source", password)
        .with("hash", hash);
    testing::run(&PasswordHash, input).unwrap()
}

fn problem(hash: &str) -> Problem {
    let input = Input::new(CHECK).with("source", "a").with("hash", hash);
    testing::run(&PasswordHash, input).unwrap_err()
}

fn create(input: Input) -> Report {
    testing::run(&PasswordHash, input.with("source", "password")).unwrap()
}

fn notes(report: &Report) -> Vec<(Tone, &str)> {
    let notes = report.parts.iter().filter_map(|part| match part {
        Part::Note(note) => Some((note.tone, note.text.as_str())),
        _ => None,
    });
    notes.collect()
}

fn is_correct(password: &str, hash: &str) -> bool {
    match notes(&check(password, hash))[0] {
        (Tone::Good, "The password is correct.") => true,
        (Tone::Bad, "The password is wrong.") => false,
        other => panic!("{other:?}"),
    }
}

/// The values come from `src/test.c` of the reference implementation of Argon2. The test
/// vectors of RFC 9106 need a secret key, which the text form does not contain.
const ARGON2ID: &str =
    "$argon2id$v=19$m=256,t=2,p=1$c29tZXNhbHQ$nf65EOgLrQMR/uIPnA4rEsF5h7TKyQwu9U1bMCHGi/4";
const ARGON2ID_LANES: &str =
    "$argon2id$v=19$m=256,t=2,p=2$c29tZXNhbHQ$bQk8UB/VmZZF4Oo79iDXuL5/0ttZwg2f/5U52iv1cDc";
/// `/usr/sbin/htpasswd -nbB` created the value for the password `password`.
const BCRYPT: &str = "$2y$04$249dATL6gv1PZtjcuJg6i.pij0Bd1wNyVBiQ/e1hwwMSYmXZDjdc.";
/// `hashlib.scrypt` of Python created the value for the password `password`.
const SCRYPT: &str =
    "$scrypt$ln=10,r=8,p=1$MDEyMzQ1Njc4OWFiY2RlZg$ZEBCzLptWM7dhpNJDU2HbQ945ovKHmVEozHkePPbSqw";
/// `hashlib.pbkdf2_hmac` of Python created the values for the password `password`.
const PBKDF2: &str =
    "$pbkdf2-sha256$i=1000,l=32$MDEyMzQ1Njc4OWFiY2RlZg$hRRjgXWkW8ResfIvBP99J/T4vkgEmMRV/0tJTOjR59I";
const LONG_SHA512: &str = "$pbkdf2-sha512$i=25001$MDEyMzQ1Njc4OWFiY2RlZmc$nMw2v0i8eFll+nKbPVhY9VLrdXLoyU+oBJl/eP2NXV53/nWSxEd50w4pmybLzZgYUUF3HhztsOwUf6l2e/1l+Gc4ftYjK8nOsVe9od0nzALiWGpUoOBg8lrZ4po3QEBZc9vhvmzapWt/hTjfjznjVU5tkKf16k5h8dlMNtvfMu2qPSUqf9sg96m6SE4oaFQWGbjkcQ5K";
const LONG_SHA256: &str = "$pbkdf2-sha256$i=20001$MDEyMzQ1Njc4OWFiY2RlZmc$2jzIWRgorsH9qxQ+MSJTFo1SkXeEfclMdFq11zUdbU9L0AsJZy6GJw";
/// The form of the Python library Passlib, which uses a dot instead of a plus sign.
const PBKDF2_PASSLIB: &str = "$pbkdf2-sha512$1000$MDEyMzQ1Njc4OWFiY2RlZg$38DzhdBT7fPaUGBlsh42VTuuKSFAIYGZJ7l6feCDLIl.K3hdPFgxxu7xuUi4gIuH6cEIoODn18xH9Ig2ryNgUw";

#[test]
fn the_hashes_of_other_programs_are_correct() {
    for hash in [
        ARGON2ID,
        ARGON2ID_LANES,
        BCRYPT,
        SCRYPT,
        PBKDF2,
        PBKDF2_PASSLIB,
    ] {
        assert!(is_correct("password", hash), "{hash}");
        assert!(is_correct("password", &format!("  {hash}\n")), "{hash}");
        assert!(!is_correct("Password", hash), "{hash}");
    }
}

/// Section 11 and section 12 of RFC 7914 contain the values.
#[test]
fn the_values_of_rfc_7914_are_correct() {
    let hash = |start: &str, salt: &str, hash: &str| {
        let encode = |bytes: &[u8]| data_encoding::BASE64_NOPAD.encode(bytes);
        let hash = bytes::from_hex(hash).unwrap();
        format!("${start}${}${}", encode(salt.as_bytes()), encode(&hash))
    };
    let scrypt = hash(
        "scrypt$ln=14,r=8,p=1",
        "SodiumChloride",
        "70 23 bd cb 3a fd 73 48 46 1c 06 cd 81 fd 38 eb
         fd a8 fb ba 90 4f 8e 3e a9 b5 43 f6 54 5d a1 f2
         d5 43 29 55 61 3f 0f cf 62 d4 97 05 24 2a 9a f9
         e6 1e 85 dc 0d 65 1e 40 df cf 01 7b 45 57 58 87",
    );
    assert!(is_correct("pleaseletmein", &scrypt));
    let scrypt = hash(
        "scrypt$ln=10,r=8,p=16",
        "NaCl",
        "fd ba be 1c 9d 34 72 00 78 56 e7 19 0d 01 e9 fe
         7c 6a d7 cb c8 23 78 30 e7 73 76 63 4b 37 31 62
         2e af 30 d9 2e 22 a3 88 6f f1 09 27 9d 98 30 da
         c7 27 af b9 4a 83 ee 6d 83 60 cb df a2 cc 06 40",
    );
    assert!(is_correct("password", &scrypt));
    let pbkdf2 = hash(
        "pbkdf2-sha256$i=1",
        "salt",
        "55 ac 04 6e 56 e3 08 9f ec 16 91 c2 25 44 b6 05
         f9 41 85 21 6d de 04 65 e6 8b 9d 57 c2 0d ac bc
         49 ca 9c cc f1 79 b6 45 99 16 64 b3 9d 77 ef 31
         7c 71 b8 45 b1 e3 0b d5 09 11 20 41 d3 a1 97 83",
    );
    assert!(is_correct("passwd", &pbkdf2));
}

#[test]
fn a_hash_shows_its_settings() {
    let report = check("password", ARGON2ID_LANES);
    assert_eq!(report.fact("Algorithm"), Some("Argon2id, version 1.3"));
    assert_eq!(report.fact("Memory"), Some("256 KiB"));
    assert_eq!(report.fact("Passes"), Some("2"));
    assert_eq!(report.fact("Parallelism"), Some("2"));
    assert_eq!(report.fact("Salt"), Some("8 bytes"));
    let (tone, text) = notes(&report)[1];
    assert_eq!(tone, Tone::Caution);
    assert!(text.contains("OWASP"), "{text}");

    let report = check("password", BCRYPT);
    assert_eq!(report.fact("Algorithm"), Some("bcrypt, version 2y"));
    assert_eq!(report.fact("Cost"), Some("4"));
    let report = check("password", SCRYPT);
    assert_eq!(report.fact("Algorithm"), Some("scrypt"));
    assert_eq!(report.fact("Memory"), Some("1 MiB"));
    let report = check("password", PBKDF2_PASSLIB);
    assert_eq!(report.fact("Algorithm"), Some("PBKDF2 with HMAC-SHA-512"));
    assert_eq!(report.fact("Iterations"), Some("1,000"));
}

#[test]
fn a_new_hash_is_correct() {
    let input = |algorithm| Input::new(CREATE).with_choice("algorithm", algorithm);
    for (input, start) in [
        (
            input("argon2id")
                .with("memory", 1_i64)
                .with("passes", 1_i64),
            "$argon2id$v=19$m=1024,t=1,p=1$",
        ),
        (input("bcrypt").with("cost", 4_i64), "$2b$04$"),
        (
            input("scrypt").with("scrypt_cost", 10_i64),
            "$scrypt$ln=10,r=8,p=1$",
        ),
        (
            input("pbkdf2").with("iterations", 1_000_i64),
            "$pbkdf2-sha256$i=1000,l=32$",
        ),
    ] {
        let report = create(input.clone());
        let hash = report.first_text().to_owned();
        assert!(hash.starts_with(start), "{hash}");
        assert!(is_correct("password", &hash), "{hash}");
        assert!(report.fact("Calculation time").is_some());
        assert_eq!(notes(&report)[0].0, Tone::Caution, "{hash}");
        // The salt is random.
        assert_ne!(create(input).first_text(), hash);
    }
}

/// The recommended values are strong enough. The test does not calculate, because a hash
/// with them needs several seconds in a build for the development.
#[test]
fn the_default_settings_are_strong() {
    for algorithm in ALGORITHMS {
        let input = Input::new(CREATE).with_choice("algorithm", algorithm.id);
        let input = testing::complete(&PasswordHash, input);
        let settings = create::settings(&input);
        assert_eq!(settings.weakness(), None, "{}", algorithm.label);
        assert!(settings.check_size(32).is_ok(), "{}", algorithm.label);
    }
}

/// `htpasswd` created the hash for 72 letters.
#[test]
fn bcrypt_does_not_use_the_end_of_a_long_password() {
    let hash = "$2y$04$gyIHTIDN9Ra/.15bO/0Ms.jqLkjpgGoz86X/aHDs38GJl9fW4iSQO";
    let long = "x".repeat(73);
    assert!(is_correct(&"x".repeat(72), hash));
    let report = check(&long, hash);
    let has_warning = |report: &Report| {
        let notes = notes(report);
        notes.iter().any(|(_, text)| text.contains("72 bytes"))
    };
    assert_eq!(notes(&report)[0].0, Tone::Good);
    assert!(has_warning(&report));
    assert!(!has_warning(&check(&"x".repeat(72), hash)));
    // Each character has three bytes.
    let input = Input::new(CREATE).with("source", "値".repeat(25));
    let input = input.with_choice("algorithm", "bcrypt").with("cost", 4_i64);
    assert!(has_warning(&testing::run(&PasswordHash, input).unwrap()));
}

#[test]
fn a_wrong_hash_has_a_problem() {
    for (hash, expected) in [
        ("5f4dcc3b5aa765d61d8327deb882cf99", "not a password hash"),
        ("$1$abcdefgh$irWbblnpmw.5z7wgBnprh0", "does not know"),
        (&BCRYPT[..40], "60 characters"),
        (
            "$2b$04$!!!dATL6gv1PZtjcuJg6i.pij0Bd1wNyVBiQ/e1hwwMSYmXZDjdc.",
            "damaged",
        ),
        (
            "$argon2id$v=19$m=256,t=2$c29tZXNhbHQ$nf65EOgL",
            "parameter p",
        ),
        (
            "$argon2id$v=19$m=x,t=2,p=1$c29tZXNhbHQ$nf65EOgL",
            "parameter m",
        ),
        ("$argon2id$v=19$m=256,t=2,p=1$c29tZXNhbHQ", "damaged"),
        (
            "$argon2id$v=18$m=256,t=2,p=1$c29tZXNhbHQ$nf65EOgL",
            "version",
        ),
        (
            "$argon2id$v=19$m=256,t=0,p=1$c29tZXNhbHQ$nf65EOgL",
            "not valid",
        ),
        (
            "$argon2id$v=19$m=4194304,t=2,p=1$c29tZXNhbHQ$nf65EOgL",
            "too high",
        ),
        (
            "$argon2id$v=19$m=256,t=4294967295,p=1$c29tZXNhbHQ$nf65EOgL",
            "too high",
        ),
        (
            "$2b$31$249dATL6gv1PZtjcuJg6i.pij0Bd1wNyVBiQ/e1hwwMSYmXZDjdc.",
            "too high",
        ),
        (
            "$2b$03$249dATL6gv1PZtjcuJg6i.pij0Bd1wNyVBiQ/e1hwwMSYmXZDjdc.",
            "not valid",
        ),
        ("$scrypt$ln=30,r=8,p=1$MDEy$ZEBC", "too high"),
        ("$scrypt$ln=200,r=8,p=1$MDEy$ZEBC", "too high"),
        (
            "$scrypt$ln=1,r=4294967295,p=4294967295$MDEy$ZEBC",
            "too high",
        ),
        ("$scrypt$ln=10,r=0,p=1$MDEy$ZEBC", "not valid"),
        ("$pbkdf2-sha256$i=4000000000$MDEy$ZEBC", "too high"),
        ("$pbkdf2-sha256$i=0$MDEy$ZEBC", "not valid"),
        ("$pbkdf2-md5$i=1$MDEy$ZEBC", "does not know"),
        ("$pbkdf2-sha256$i=1$MDEy$", "damaged"),
    ] {
        let problem = problem(hash);
        assert!(problem.message.contains(expected), "{hash}: {problem:?}");
        assert_eq!(problem.field, Some("hash"), "{hash}");
    }
}

#[test]
fn the_password_is_never_in_the_result() {
    let secret = "a secret of the test";
    let report = check(secret, BCRYPT);
    assert!(!format!("{report:?}").contains(secret));
}

#[test]
fn each_mode_has_its_button() {
    let label = |mode| match PasswordHash.trigger(&Input::new(mode)) {
        Trigger::Request { label } => label,
        other => panic!("{other:?}"),
    };
    assert_eq!(label(CREATE), "Create");
    assert_eq!(label(CHECK), "Check");
}

#[test]
fn the_start_page_knows_the_forms() {
    for (hash, description) in [
        (ARGON2ID, "Argon2id password hash"),
        (BCRYPT, "bcrypt password hash with cost 4"),
        (SCRYPT, "scrypt password hash"),
        (PBKDF2, "PBKDF2 password hash with 1,000 iterations"),
    ] {
        let recognition = PasswordHash.recognize(Clip::Text(hash)).unwrap();
        assert_eq!(recognition.confidence, Confidence::Certain);
        assert_eq!(recognition.description, description);
        assert_eq!(recognition.input.mode(), CHECK);
        assert_eq!(recognition.input.text("hash"), hash);
        assert_eq!(PasswordHash.receive(&hash.into()), Some(recognition.input));
    }
    assert!(
        PasswordHash
            .recognize(Clip::Text("$2 for a coffee"))
            .is_none()
    );
    // The tool explains what is wrong with a damaged hash.
    assert!(PasswordHash.recognize(Clip::Text(&BCRYPT[..40])).is_some());
    assert!(PasswordHash.receive(&"a text".into()).is_none());
}

/// `hashlib.pbkdf2_hmac` of Python created the values for the password `password`. The
/// lengths need several blocks, and the last block is not complete.
#[test]
fn a_long_hash_of_pbkdf2_has_several_blocks() {
    for hash in [LONG_SHA512, LONG_SHA256] {
        assert!(is_correct("password", hash), "{hash}");
        assert!(!is_correct("Password", hash), "{hash}");
    }
}

#[test]
fn a_cancellation_stops_pbkdf2() {
    let hash = format!("$pbkdf2-sha256$i=9000000$MDEy${}", "A".repeat(43));
    let input = Input::new(CHECK).with("source", "a").with("hash", hash);
    let input = testing::complete(&PasswordHash, input);
    let control = Control::default();
    std::thread::scope(|scope| {
        let run = scope.spawn(|| PasswordHash.run(&input, &control));
        while control.progress().is_none_or(|progress| progress.done == 0) {
            assert!(!run.is_finished());
            std::thread::yield_now();
        }
        assert_eq!(control.progress().unwrap().total, Some(9_000_000));
        let start = Instant::now();
        control.cancel();
        assert!(run.join().unwrap().unwrap_err().is_canceled());
        assert!(start.elapsed().as_secs() < 2);
    });
}

#[test]
fn the_length_of_a_hash_changes_the_limit() {
    // A hash with 512 bytes has 16 blocks of SHA-256 or 8 blocks of SHA-512.
    let limit = |name: &str, iterations: u32, length: usize| {
        let hash = data_encoding::BASE64_NOPAD.encode(&vec![0; length]);
        let hash = format!("$pbkdf2-{name}$i={iterations}$MDEy${hash}");
        let stored = Stored::read(&hash).unwrap();
        stored.settings.check_size(length)
    };
    assert_eq!(limit("sha256", 10_000_000, 32), Ok(()));
    assert_eq!(limit("sha256", 625_000, 512), Ok(()));
    assert_eq!(limit("sha512", 1_000_000, 512), Ok(()));
    for (name, iterations, length, text) in [
        ("sha256", 10_000_001, 32, "10,000,000"),
        ("sha256", 5_000_001, 33, "5,000,000"),
        ("sha256", 625_001, 512, "625,000"),
        ("sha512", 8_000_001, 64, "8,000,000"),
        ("sha512", 1_000_001, 512, "1,000,000"),
    ] {
        let problem = limit(name, iterations, length).unwrap_err();
        assert!(problem.message.contains("too high"), "{problem:?}");
        assert!(problem.hint.contains(text), "{problem:?}");
    }
}

/// RFC 7914, 5 and 6: scrypt needs 128 * r * N bytes and 128 * r * p bytes.
#[test]
fn the_parallelism_of_scrypt_needs_memory() {
    let check = |log_n, r, p| Settings::Scrypt { log_n, r, p }.check_size(32);
    assert_eq!(check(17, 8, 1), Ok(()));
    assert_eq!(check(1, 1, 8_000_000), Ok(()));
    let problem = check(1, 1, 9_000_000).unwrap_err();
    assert!(problem.message.contains("memory"), "{problem:?}");
}

#[test]
fn the_debug_output_contains_only_the_settings() {
    let stored = Stored::read(PBKDF2).unwrap();
    let output = format!("{stored:?}");
    assert!(output.contains("iterations: 1000"), "{output}");
    assert!(
        !output.contains("hRRjgXWkW8") && !output.contains("133, 20"),
        "{output}"
    );
}
