use std::fs;

use kogu_tool::{Clip, Confidence, Input, Part, Problem, Report, Tone, Tool as _, testing};

use super::*;
use crate::bytes;

// `/usr/bin/openssl` (LibreSSL 3.3.6) created all files. The keys are only for tests. All
// files except the elliptic curve and the short key contain the same key.
macro_rules! fixture {
    ($name:literal) => {
        include_str!(concat!("../../fixtures/rsa/", $name))
    };
}

const PRIVATE: &str = fixture!("private-pkcs8.pem");
const PRIVATE_PKCS1: &str = fixture!("private-pkcs1.pem");
const ENCRYPTED: &str = fixture!("private-encrypted.pem");
const SHORT: &str = fixture!("private-1024.pem");
const PUBLIC: &str = fixture!("public.pem");
const PUBLIC_PKCS1: &str = fixture!("public-pkcs1.pem");
/// The passphrase of the encrypted keys.
const PASSWORD: &str = "kogu-test";
/// The text of all ciphertexts and of all signatures.
const MESSAGE: &str = "Kogu 日本語";

fn run(input: Input) -> Result<Report, Problem> {
    testing::run(&Rsa, input)
}

fn notes(report: &Report) -> Vec<(Tone, &str)> {
    let notes = report.parts.iter().filter_map(|part| match part {
        Part::Note(note) => Some((note.tone, note.text.as_str())),
        _ => None,
    });
    notes.collect()
}

fn texts(report: &Report) -> Vec<&kogu_tool::Text> {
    let texts = report.parts.iter().filter_map(|part| match part {
        Part::Text(text) => Some(text),
        _ => None,
    });
    texts.collect()
}

fn decrypt(key: &str, padding: &'static str, ciphertext: &str) -> Input {
    Input::new(DECRYPT)
        .with("source", ciphertext)
        .with(KEY, key)
        .with_choice("padding", padding)
}

fn verify(scheme: &'static str, hash: &'static str, signature: &str) -> Input {
    Input::new(VERIFY)
        .with("source", MESSAGE)
        .with(KEY, PUBLIC)
        .with("signature", signature)
        .with_choice("scheme", scheme)
        .with_choice("hash", hash)
}

fn is_valid(input: Input) -> bool {
    match notes(&run(input).unwrap())[0] {
        (Tone::Good, "The signature is valid.") => true,
        (Tone::Bad, "The signature is not valid.") => false,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_new_key_can_sign_and_encrypt() {
    let input = Input::new(CREATE)
        .with_choice("bits", "2048")
        .with(PASSPHRASE, PASSWORD);
    let report = run(input).unwrap();
    let [private, public] = texts(&report)[..] else {
        panic!("{report:?}");
    };
    assert!(private.is_secret && !public.is_secret);
    let begin = "-----BEGIN ENCRYPTED PRIVATE KEY-----\n";
    assert!(private.content.starts_with(begin));
    assert!(public.content.starts_with("-----BEGIN PUBLIC KEY-----\n"));
    assert_eq!(report.fact("Type"), Some("RSA, 2048 bits"));
    assert_eq!(report.fact("Encryption"), Some("AES-256-CBC"));
    assert!(!format!("{report:?}").contains(&private.content));

    let input = Input::new(SIGN)
        .with("source", MESSAGE)
        .with(KEY, private.content.as_str())
        .with(PASSPHRASE, PASSWORD);
    let signature = run(input).unwrap().first_text().to_owned();
    assert!(is_valid(
        verify("pkcs1", "sha256", &signature).with(KEY, public.content.as_str())
    ));
}

/// The search for the prime numbers of a short key needs less time.
#[test]
fn a_new_key_has_the_selected_form() {
    let pkcs1 = create::pair(1024, create::PKCS1, "").unwrap();
    let begin = "-----BEGIN RSA PRIVATE KEY-----\n";
    assert!(pkcs1.private.starts_with(begin));
    let pkcs8 = create::pair(1024, create::PKCS8, "").unwrap();
    assert!(pkcs8.private.starts_with("-----BEGIN PRIVATE KEY-----\n"));
    assert_ne!(pkcs1.public, pkcs8.public);
    for pair in [pkcs1, pkcs8] {
        let key = key::read(&pair.private, "", &Control::default()).unwrap();
        assert_eq!(key.public(), &pair.key);
        let key = key::read(&pair.public, "", &Control::default()).unwrap();
        assert_eq!(key.public(), &pair.key);
    }
}

#[test]
fn a_key_of_pkcs_1_has_no_passphrase() {
    let mut input = Input::new(CREATE).with(PASSPHRASE, PASSWORD);
    let has_passphrase =
        |input: &Input| Rsa.fields(input).iter().any(|field| field.id == PASSPHRASE);
    assert!(has_passphrase(&testing::complete(&Rsa, input.clone())));
    input = input
        .with_choice("form", create::PKCS1)
        .with_choice("bits", "2048");
    assert!(!has_passphrase(&input));
    let report = run(input).unwrap();
    assert!(
        report
            .first_text()
            .starts_with("-----BEGIN RSA PRIVATE KEY")
    );
    assert_eq!(report.fact("Encryption"), Some("None"));
}

#[test]
fn a_cancellation_stops_the_search() {
    let input = testing::complete(&Rsa, Input::new(CREATE).with_choice("bits", "4096"));
    let control = Control::default();
    let copy = control.clone();
    let cancel = std::thread::spawn(move || copy.cancel());
    let problem = Rsa.run(&input, &control).unwrap_err();
    cancel.join().unwrap();
    assert!(problem.is_canceled());
}

/// `openssl pkey -pubin -outform DER | openssl sha256` printed the value.
#[test]
fn the_fingerprint_is_the_hash_of_the_public_key() {
    let key = key::read(PRIVATE, "", &Control::default()).unwrap();
    let expected = "8531106828ceeae1bfc969bb77677bd2494f38f89af064e3b1a91d2cb213ef1c";
    let fingerprint = create::fingerprint(key.public()).unwrap();
    assert_eq!(bytes::from_hex(&fingerprint), bytes::from_hex(expected));
}

#[test]
fn the_ciphertexts_of_openssl_are_readable() {
    let oaep = fixture!("ciphertext-oaep-sha256.txt");
    for key in [PRIVATE, PRIVATE_PKCS1] {
        let report = run(decrypt(key, "oaep-sha256", oaep)).unwrap();
        assert_eq!(report.first_text(), MESSAGE);
    }
    let input = decrypt(ENCRYPTED, "oaep-sha256", oaep).with(PASSPHRASE, PASSWORD);
    assert_eq!(run(input).unwrap().first_text(), MESSAGE);
    let oaep = fixture!("ciphertext-oaep-sha1.txt");
    let report = run(decrypt(PRIVATE, "oaep-sha1", oaep)).unwrap();
    assert_eq!(report.first_text(), MESSAGE);
    let pkcs1 = fixture!("ciphertext-pkcs1.txt");
    let report = run(decrypt(PRIVATE, "pkcs1", pkcs1)).unwrap();
    assert_eq!(report.first_text(), MESSAGE);
    assert_eq!(notes(&report)[0].0, Tone::Caution);
}

#[test]
fn a_ciphertext_has_two_text_forms_and_a_binary_form() {
    let ciphertext = bytes::from_base64(fixture!("ciphertext-oaep-sha256.txt")).unwrap();
    let hex = bytes::hex_with_colons(&ciphertext);
    let input = decrypt(PRIVATE, "oaep-sha256", &hex).with_choice(form::FORM, form::HEXADECIMAL);
    assert_eq!(run(input).unwrap().first_text(), MESSAGE);
    let problem = run(decrypt(PRIVATE, "oaep-sha256", &bytes::hex(&ciphertext))).unwrap_err();
    assert_eq!(problem.message, "The ciphertext is not Base64.");
    assert_eq!(problem.hint, "Select Hexadecimal.");
    assert_eq!(problem.field, Some("source"));

    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("ciphertext.bin");
    fs::write(&path, ciphertext).unwrap();
    let input = decrypt(PRIVATE, "oaep-sha256", "").with("source", vec![path]);
    assert_eq!(run(input).unwrap().first_text(), MESSAGE);
}

#[test]
fn an_encrypted_text_returns() {
    for (padding, limit) in [("oaep-sha256", 190), ("oaep-sha1", 214), ("pkcs1", 245)] {
        // RFC 8017 defines the limits: k - 2 hLen - 2 and k - 11 for a key with k bytes.
        for source in ["値".to_owned(), "a".repeat(limit)] {
            let input = Input::new(ENCRYPT)
                .with("source", source.as_str())
                .with(KEY, PUBLIC)
                .with_choice("padding", padding);
            let ciphertext = run(input).unwrap().first_text().to_owned();
            let report = run(decrypt(PRIVATE, padding, &ciphertext)).unwrap();
            assert_eq!(report.first_text(), source, "{padding}");
        }
        let input = Input::new(ENCRYPT)
            .with("source", "a".repeat(limit + 1))
            .with(KEY, PUBLIC)
            .with_choice("padding", padding);
        let problem = run(input).unwrap_err();
        let expected = format!(
            "The source has {} bytes, but the key and the padding permit at most {limit} bytes.",
            limit + 1
        );
        assert_eq!(problem.message, expected);
        assert_eq!(problem.field, Some("source"));
    }
}

#[test]
fn a_wrong_ciphertext_is_a_problem() {
    let problem = |source: &str| run(decrypt(PRIVATE, "oaep-sha256", source)).unwrap_err();
    let other = problem(fixture!("ciphertext-oaep-sha1.txt"));
    assert!(other.message.contains("does not belong"), "{other:?}");
    let short = problem("AAAA");
    let expected = "The ciphertext has 3 bytes, but the key needs 256 bytes.";
    assert_eq!(short.message, expected);
    assert_eq!(problem("値").message, "The ciphertext is not Base64.");
    let public = run(decrypt(PUBLIC, "oaep-sha256", "AAAA")).unwrap_err();
    assert!(public.message.contains("needs the private key"));
    assert_eq!(public.field, Some(KEY));
}

#[test]
fn decrypted_bytes_can_be_binary() {
    let key = key::read(PUBLIC, "", &Control::default()).unwrap();
    let padding = crypt::Padding::OaepSha256;
    let ciphertext = padding.encrypt(key.public(), &[0xFF, 0]).unwrap().unwrap();
    let input = decrypt(PRIVATE, "oaep-sha256", &bytes::base64(&ciphertext));
    let report = run(input).unwrap();
    let Some(Part::Bytes(content)) = report.parts.get(1) else {
        panic!("{report:?}");
    };
    assert_eq!(content.content[..], [0xFF, 0]);
}

#[test]
fn the_signatures_of_openssl_are_valid() {
    let signatures = [
        ("pkcs1", "sha256", fixture!("signature-pkcs1-sha256.txt")),
        ("pkcs1", "sha384", fixture!("signature-pkcs1-sha384.txt")),
        ("pkcs1", "sha512", fixture!("signature-pkcs1-sha512.txt")),
        ("pss", "sha256", fixture!("signature-pss-sha256.txt")),
        ("pss", "sha384", fixture!("signature-pss-sha384.txt")),
        ("pss", "sha512", fixture!("signature-pss-sha512.txt")),
        ("pss", "sha256", fixture!("signature-pss-short-salt.txt")),
    ];
    for (scheme, hash, signature) in signatures {
        let input = verify(scheme, hash, signature);
        assert!(is_valid(input.clone()), "{scheme} {hash}");
        assert!(is_valid(input.clone().with(KEY, PUBLIC_PKCS1)));
        assert!(!is_valid(input.clone().with("source", "Kogu 日本語\n")));
        let other = if scheme == "pss" { "pkcs1" } else { "pss" };
        assert!(!is_valid(input.with_choice("scheme", other)));
    }
}

/// The signatures of PKCS #1 v1.5 contain no random part, so both programs create the same.
#[test]
fn a_signature_is_equal_to_the_signature_of_openssl() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("message.txt");
    fs::write(&path, MESSAGE).unwrap();
    let expected = bytes::from_base64(fixture!("signature-pkcs1-sha384.txt")).unwrap();
    let input = Input::new(SIGN)
        .with("source", vec![path])
        .with(KEY, PRIVATE)
        .with_choice("hash", "sha384");
    let signature = run(input.clone()).unwrap().first_text().to_owned();
    assert_eq!(bytes::from_base64(&signature).unwrap(), expected);
    let input = input.with_choice(form::FORM, form::HEXADECIMAL);
    let hex = run(input).unwrap().first_text().to_owned();
    assert_eq!(hex, bytes::hex(&expected));
    assert!(is_valid(verify("pkcs1", "sha384", &hex)));
}

#[test]
fn a_signature_with_pss_is_valid() {
    for hash in ["sha256", "sha384", "sha512"] {
        let input = Input::new(SIGN)
            .with("source", MESSAGE)
            .with(KEY, PRIVATE)
            .with_choice("scheme", "pss")
            .with_choice("hash", hash);
        let signature = run(input).unwrap().first_text().to_owned();
        assert!(is_valid(verify("pss", hash, &signature)));
    }
}

#[test]
fn a_wrong_signature_has_a_reason() {
    let problem = |signature: &str| run(verify("pkcs1", "sha256", signature)).unwrap_err();
    let short = problem("AAECAw==");
    let expected = "The signature has 4 bytes, but the key needs 256 bytes.";
    assert_eq!(short.message, expected);
    assert_eq!(short.field, Some("signature"));
    let text = problem("値");
    let expected = "The signature is not Base64 and not hexadecimal.";
    assert_eq!(text.message, expected);
}

#[test]
fn a_short_key_has_a_warning() {
    let input = Input::new(SIGN).with("source", "a").with(KEY, SHORT);
    let report = run(input.clone()).unwrap();
    let (tone, text) = notes(&report)[0];
    assert_eq!(tone, Tone::Caution);
    assert!(text.contains("1024 bits"), "{text}");
    // A hash of 64 bytes and a salt of 64 bytes do not fit into 128 bytes.
    let input = input
        .with_choice("scheme", "pss")
        .with_choice("hash", "sha512");
    let problem = run(input).unwrap_err();
    assert!(problem.message.contains("cannot create"), "{problem:?}");
}

#[test]
fn a_wrong_passphrase_is_a_problem_of_its_field() {
    let problem = |passphrase: &str| {
        let input = Input::new(SIGN)
            .with("source", "a")
            .with(KEY, ENCRYPTED)
            .with(PASSPHRASE, passphrase);
        run(input).unwrap_err()
    };
    assert!(problem("").message.contains("is encrypted"));
    assert_eq!(problem("").field, Some(PASSPHRASE));
    let wrong = problem("kogu-Test");
    assert_eq!(wrong.message, "The passphrase of the key is wrong.");
    assert_eq!(wrong.field, Some(PASSPHRASE));
}

#[test]
fn a_wrong_key_has_a_reason() {
    let problem = |key: &str| {
        let input = Input::new(SIGN).with("source", "a").with(KEY, key);
        let problem = run(input).unwrap_err();
        assert_eq!(problem.field, Some(KEY));
        problem
    };
    let curve = fixture!("elliptic-curve.pem");
    let curve_problem = problem(curve);
    let expected = "The key is an elliptic curve key, not an RSA key.";
    assert_eq!(curve_problem.message, expected);
    let start = curve.find("-----BEGIN").unwrap();
    assert_eq!(curve_problem.place, Some(start..curve.trim_end().len()));

    let old = problem(fixture!("private-traditional.pem"));
    assert!(old.message.contains("old encryption"), "{old:?}");
    let des = problem(fixture!("private-md5-des.pem"));
    assert!(des.message.contains("does not know"), "{des:?}");
    assert!(problem("a").message.contains("not a PEM text"));
    assert!(problem("ssh-rsa AAAA").message.contains("OpenSSH"));
    let damaged = [
        "-----BEGIN PRIVATE KEY-----",
        "-----BEGIN PRIVATE KEY-----\n-----END PRIVATE KEY-----",
        "-----BEGIN PRIVATE KEY-----\n値\n-----END PRIVATE KEY-----",
        "-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----",
    ];
    for key in damaged {
        assert!(problem(key).message.contains("damaged"), "{key}");
    }
    let certificate = "-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----";
    assert!(problem(certificate).message.contains("a certificate"));
    let numbers = "-----BEGIN RSA PRIVATE KEY-----\nAAAA\n-----END RSA PRIVATE KEY-----";
    assert!(problem(numbers).message.contains("not usable"));
}

/// An encrypted key can require hours of calculation, so the tool rejects a high number.
#[test]
fn an_expensive_passphrase_is_a_problem() {
    let block = pem::blocks(ENCRYPTED).remove(0);
    let mut der = bytes::from_base64(block.body.unwrap()).unwrap();
    // `openssl asn1parse` shows the number of iterations 0x0800 at the position 44.
    assert_eq!(der[44..48], [0x02, 0x02, 0x08, 0x00]);
    der.splice(44..48, [0x02, 0x04, 0x05, 0xF5, 0xE1, 0x00]);
    for position in [3, 5, 18, 20, 33] {
        der[position] += 2;
    }
    let key = format!(
        "-----BEGIN ENCRYPTED PRIVATE KEY-----\n{}\n-----END ENCRYPTED PRIVATE KEY-----",
        bytes::base64(&der)
    );
    let input = Input::new(SIGN)
        .with("source", "a")
        .with(KEY, key)
        .with(PASSPHRASE, PASSWORD);
    let problem = run(input).unwrap_err();
    assert!(
        problem.message.contains("more time or memory"),
        "{problem:?}"
    );
}

#[test]
fn the_start_page_knows_rsa_keys() {
    let recognize = |text: &str| {
        let found = Rsa.recognize(Clip::Text(text))?;
        Some((found.confidence, found.description, found.input.mode()))
    };
    let start = |text: &'static str| text[text.find("-----BEGIN").unwrap()..].trim_end();
    let (confidence, description, mode) = recognize(start(PUBLIC)).unwrap();
    assert_eq!(confidence, Confidence::Certain);
    assert_eq!(description, "RSA public key with 2048 bits");
    assert_eq!(mode, ENCRYPT);
    let (_, description, mode) = recognize(start(PRIVATE_PKCS1)).unwrap();
    assert_eq!(description, "RSA private key with 2048 bits");
    assert_eq!(mode, SIGN);
    let (confidence, ..) = recognize(start(ENCRYPTED)).unwrap();
    assert_eq!(confidence, Confidence::Likely);
    assert_eq!(recognize(start(fixture!("elliptic-curve.pem"))), None);
    assert_eq!(recognize("Kogu"), None);
}
