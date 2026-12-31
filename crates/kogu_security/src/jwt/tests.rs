use kogu_tool::{Clip, Confidence, Input, Part, Report, Text, Tone, Tool, testing};
use serde_json::Value;

use super::{key::Key, *};
use crate::pem;

/// 1 January 2026, 00:00:00 UTC. `date -u -r 1767225600` prints the date.
const NOW: i64 = 1_767_225_600;

fn read(token: &str, key: &str, form: &'static str) -> Report {
    let input = Input::new(READ)
        .with("source", token)
        .with("key", key)
        .with_choice("key_form", form);
    read::read(&input, &Clock::fixed(NOW)).unwrap()
}

fn notes(report: &Report) -> Vec<(Tone, &str)> {
    let notes = report.parts.iter().filter_map(|part| match part {
        Part::Note(note) => Some((note.tone, note.text.as_str())),
        _ => None,
    });
    notes.collect()
}

fn text<'a>(report: &'a Report, title: &str) -> &'a Text {
    let mut texts = report.parts.iter().filter_map(|part| match part {
        Part::Text(text) => Some(text),
        _ => None,
    });
    texts.find(|text| text.title == title).unwrap()
}

/// Returns the keys and the tokens of RFC 7515, RFC 7520, and RFC 8037. A script copied
/// them from the texts of the RFCs.
fn rfc_examples() -> Vec<(String, Value, String)> {
    let file: Value = serde_json::from_str(include_str!("../../testdata/jws.json")).unwrap();
    let examples = file["examples"].as_array().unwrap().iter();
    examples
        .map(|example| {
            let text = |name: &str| example[name].as_str().unwrap().to_owned();
            (text("source"), example["key"].clone(), text("token"))
        })
        .collect()
}

#[test]
fn the_examples_of_the_rfcs_are_valid() {
    let examples = rfc_examples();
    assert_eq!(examples.len(), 8);
    for (source, key, token) in &examples {
        let report = read(token, &key.to_string(), DETECT);
        let first = notes(&report)[0];
        assert_eq!(first, (Tone::Good, "The signature is valid."), "{source}");

        // The public part of the key is sufficient.
        let mut public = key.clone();
        if key["kty"] != "oct" {
            for secret in ["d", "p", "q", "dp", "dq", "qi"] {
                public.as_object_mut().unwrap().remove(secret);
            }
            let set = serde_json::json!({ "keys": [{ "kty": "unknown" }, public] });
            let report = read(token, &set.to_string(), DETECT);
            assert_eq!(notes(&report)[0].0, Tone::Good, "{source}");
        }

        // Another payload has another signature.
        let (header, rest) = token.split_once('.').unwrap();
        let (_, signature) = rest.split_once('.').unwrap();
        let changed = format!("{header}.eyJhIjoxfQ.{signature}");
        let report = read(&changed, &key.to_string(), DETECT);
        assert_eq!(notes(&report)[0].0, Tone::Bad, "{source}");
    }
}

#[test]
fn the_claims_have_names_and_local_times() {
    // RFC 7515, A.1. The time 1300819380 is 22 March 2011, 18:43:00 UTC.
    let (_, _, token) = rfc_examples().remove(0);
    let report = read(&format!(" Bearer {token}\n"), "", DETECT);
    assert_eq!(
        notes(&report),
        [
            (
                Tone::Plain,
                "The signature is not checked, because the key is missing."
            ),
            (Tone::Bad, "The token expired 14 years ago."),
        ]
    );
    assert_eq!(report.fact("Algorithm"), Some("HS256"));
    assert_eq!(report.fact("Issuer"), Some("joe"));
    assert_eq!(report.fact("Expires"), Some("2011-03-22 18:43:00 +00:00"));
    let payload =
        "{\n  \"iss\": \"joe\",\n  \"exp\": 1300819380,\n  \"http://example.com/is_root\": true\n}";
    assert_eq!(report.first_text(), payload);
    assert_eq!(
        text(&report, "Header").content,
        "{\n  \"typ\": \"JWT\",\n  \"alg\": \"HS256\"\n}"
    );
}

#[test]
fn a_token_without_a_signature_is_dangerous() {
    // RFC 7519, 6.1.
    let token = "eyJhbGciOiJub25lIn0.eyJpc3MiOiJqb2UiLA0KICJleHAiOjEzMDA4MTkzODAsDQogImh0dHA6Ly9leGFtcGxlLmNvbS9pc19yb290Ijp0cnVlfQ.";
    for key in ["", "secret"] {
        let report = read(token, key, DETECT);
        let (tone, text) = notes(&report)[0];
        assert_eq!(tone, Tone::Bad);
        assert!(text.contains("no signature"), "{text}");
    }
}

/// Tokens from `hmac` and `hashlib` of Python with the secret `EXAMPLE_SECRET`.
const HS384: &str = "eyJhbGciOiJIUzM4NCIsInR5cCI6IkpXVCJ9.eyJhIjoxfQ.nRGqYbYXJGndNLvPcJSQ6aSsO7e3dMq6jFopXmdA6zheTgIFKxjtfHDR_uzgRJMB";
const HS512: &str = "eyJhbGciOiJIUzUxMiIsInR5cCI6IkpXVCJ9.eyJhIjoxfQ.Qpx8lrrppbwUxja276eRCoJHJY31eLy6ayMNozY4b9kiqyDYHTlgdPq_QfFdZJJ8R5GZ93SRg-gFmZCH9wU3aQ";
/// A secret of 32 bytes in Base64, and tokens for its bytes and for its text. Python
/// calculated them.
const BINARY_SECRET: &str = "+vv8/f7/AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBk=";
const TOKEN_FOR_BYTES: &str =
    "eyJhbGciOiJIUzI1NiJ9.eyJhIjoxfQ.RVE2TAIN32eMbNaoCbuSQTkzLXqNTttkAd626hsuG6A";
const TOKEN_FOR_TEXT: &str =
    "eyJhbGciOiJIUzI1NiJ9.eyJhIjoxfQ.ACreY3dCUUNNIK-zDhcnrixg3NW_fLJLBbQIaDkI6Bc";

#[test]
fn a_secret_can_be_a_text_or_base64() {
    let tone = |token, key: &str, form| notes(&read(token, key, form))[0].0;
    assert_eq!(tone(HS384, EXAMPLE_SECRET, TEXT), Tone::Good);
    assert_eq!(tone(HS512, EXAMPLE_SECRET, DETECT), Tone::Good);
    // An editor adds a line break at the end of a file.
    assert_eq!(
        tone(HS512, &format!("{EXAMPLE_SECRET}\n"), DETECT),
        Tone::Good
    );
    assert_eq!(tone(TOKEN_FOR_BYTES, BINARY_SECRET, DETECT), Tone::Good);
    assert_eq!(tone(TOKEN_FOR_BYTES, BINARY_SECRET, BASE64), Tone::Good);
    assert_eq!(tone(TOKEN_FOR_BYTES, BINARY_SECRET, TEXT), Tone::Bad);
    assert_eq!(tone(TOKEN_FOR_TEXT, BINARY_SECRET, DETECT), Tone::Good);
    assert_eq!(tone(TOKEN_FOR_TEXT, BINARY_SECRET, BASE64), Tone::Bad);
    let url = "-vv8_f7_AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBk";
    assert_eq!(tone(TOKEN_FOR_BYTES, url, BASE64_URL), Tone::Good);
    assert_eq!(tone(TOKEN_FOR_BYTES, url, DETECT), Tone::Good);
    let report = read(TOKEN_FOR_BYTES, url, DETECT);
    assert_eq!(report.fact("Key"), Some("Secret, 32 bytes"));
    // The text is not Base64.
    let report = read(TOKEN_FOR_BYTES, "a!", BASE64);
    assert_eq!(notes(&report)[0].0, Tone::Bad);
}

#[test]
fn a_public_key_is_never_the_secret_of_an_hmac() {
    // An attacker signs with the text of the public key. The value comes from `hmac` of
    // Python with the content of the file as the secret.
    let token = include_str!("../../testdata/confused.jwt").trim();
    let public = include_str!("../../testdata/p256-public.pem");
    for form in [DETECT, TEXT] {
        let report = read(token, public, form);
        let (tone, text) = notes(&report)[0];
        assert_eq!(tone, Tone::Bad);
        assert!(text.contains("not checked"), "{text}");
        assert!(text.contains("P-256"), "{text}");
    }
    // The opposite mistake is a secret for a method with a public key.
    let rs256 = &rfc_examples()[1].2;
    let report = read(rs256, "secret", DETECT);
    let (tone, text) = notes(&report)[0];
    assert_eq!(tone, Tone::Bad);
    assert!(text.contains("RSA"), "{text}");
}

#[test]
fn a_key_set_needs_the_key_with_the_id() {
    let (_, key, token) = rfc_examples().remove(6);
    let mut other = key.clone();
    other["kid"] = "other".into();
    let set = serde_json::json!({ "keys": [other] });
    let report = read(&token, &set.to_string(), DETECT);
    let (tone, text) = notes(&report)[0];
    assert_eq!(tone, Tone::Bad);
    assert!(text.contains("bilbo.baggins@hobbiton.example"), "{text}");
    let set = serde_json::json!({ "keys": [other, key] });
    assert_eq!(
        notes(&read(&token, &set.to_string(), DETECT))[0].0,
        Tone::Good
    );
}

fn token(header: &str, payload: &str) -> String {
    let encode = |text: &str| data_encoding::BASE64URL_NOPAD.encode(text.as_bytes());
    format!("{}.{}.AAAA", encode(header), encode(payload))
}

#[test]
fn a_time_outside_the_range_is_visible() {
    let hs256 = r#"{"alg":"HS256"}"#;
    let report = |payload| read(&token(hs256, payload), "", DETECT);
    let second = |payload| {
        let report = report(payload);
        let (tone, text) = notes(&report)[1];
        (tone, text.to_owned())
    };
    let never = (
        Tone::Caution,
        "The token never expires, because it has no expiration time.".to_owned(),
    );
    assert_eq!(second("{}"), never);
    assert_eq!(second(r#"{"exp":1767225600}"#).0, Tone::Bad);
    assert_eq!(notes(&report(r#"{"exp":1767225601}"#)).len(), 1);
    assert_eq!(notes(&report(r#"{"exp":1767225600.5}"#)).len(), 2);
    let early = second(r#"{"exp":1767229200,"nbf":1767225900}"#);
    assert_eq!(early.0, Tone::Caution);
    assert_eq!(
        early.1,
        "The token is not valid yet. It becomes valid in 5 minutes."
    );
    // JavaScript counts milliseconds.
    let long = second(r#"{"exp":1767229200000}"#);
    assert!(long.1.contains("milliseconds"), "{}", long.1);
    for payload in [
        r#"{"exp":"tomorrow"}"#,
        r#"{"exp":1e300}"#,
        r#"{"exp":-1e300}"#,
    ] {
        assert_eq!(second(payload).0, Tone::Caution, "{payload}");
    }
}

#[test]
fn a_payload_can_be_another_text() {
    let (_, key, token) = rfc_examples().remove(3);
    let report = read(&token, &key.to_string(), DETECT);
    assert_eq!(report.first_text(), "Example of Ed25519 signing");
    assert_eq!(notes(&report)[1].0, Tone::Caution);
}

#[test]
fn an_unknown_method_is_not_a_wrong_signature() {
    let report = read(&token(r#"{"alg":"ES256K"}"#, "{}"), "secret", DETECT);
    let (tone, text) = notes(&report)[0];
    assert_eq!(tone, Tone::Caution);
    assert!(text.contains("ES256K"), "{text}");
    let critical = r#"{"alg":"HS256","crit":["b64"],"b64":false}"#;
    let report = read(&token(critical, "{}"), "secret", DETECT);
    let (tone, text) = notes(&report)[0];
    assert_eq!(tone, Tone::Caution);
    assert!(text.contains("b64"), "{text}");
    let report = read(&token("{}", "{}"), "secret", DETECT);
    assert_eq!(notes(&report)[0].0, Tone::Bad);
}

#[test]
fn a_wrong_token_has_the_place_of_the_mistake() {
    let problem = |source: &str| {
        let input = Input::new(READ).with("source", source);
        read::read(&input, &Clock::fixed(NOW)).unwrap_err()
    };
    let one = problem("abc");
    assert_eq!(one.message, "A token has 3 parts, but the text has 1 part.");
    assert_eq!(one.field, Some("source"));
    assert!(problem("a.b.c.d.e").message.contains("encrypted"));
    let wrong = problem("  eyJhbGciOiJIUzI1NiJ9.a*b.c");
    assert_eq!(wrong.place, Some(24..25));
    let wrong = problem("eyJhbGciOiJIUzI1NiJ9.a値.c");
    assert_eq!(wrong.place, Some(22..25));
    assert_eq!(problem("eyJh.e30.c").place, Some(0..4));
    assert_eq!(problem("e30.a.c").place, Some(4..5));
    assert!(problem("Bearer ").message.contains("1 part"));
}

#[test]
fn a_wrong_key_leaves_the_content_visible() {
    for key in [
        "-----BEGIN PUBLIC KEY-----\nAAAA",
        "-----BEGIN PUBLIC KEY-----\nAAAA\n-----END PUBLIC KEY-----",
        "-----BEGIN ENCRYPTED PRIVATE KEY-----\nAAAA\n-----END ENCRYPTED PRIVATE KEY-----",
        "{\"kty\":\"RSA\"}",
        "{\"keys\":[]}",
        "{\"keys\":1}",
        "{\"kty\":1}",
    ] {
        let report = read(HS384, key, DETECT);
        let (tone, _) = notes(&report)[0];
        assert_eq!(tone, Tone::Bad, "{key}");
        assert_eq!(report.first_text(), "{\n  \"a\": 1\n}", "{key}");
    }
}

fn create(input: Input) -> Result<Report, Problem> {
    let input = testing::complete(&Jwt, input);
    create::create(&input, &Clock::fixed(NOW))
}

fn new_token(claims: &str, algorithm: &'static str, key: &str) -> Input {
    Input::new(CREATE)
        .with("source", claims)
        .with_choice("algorithm", algorithm)
        .with("key", key)
}

#[test]
fn a_new_token_has_the_same_bytes_as_in_python() {
    let report = create(new_token(r#"{ "a": 1 }"#, "HS384", EXAMPLE_SECRET)).unwrap();
    assert_eq!(report.first_text(), HS384);
    let report = create(new_token(r#"{"a":1}"#, "HS512", EXAMPLE_SECRET)).unwrap();
    assert_eq!(report.first_text(), HS512);
}

#[test]
fn a_new_token_is_valid_for_the_public_key() {
    let examples = rfc_examples();
    let rsa = examples[1].1.to_string();
    let ed25519 = include_str!("../../testdata/ed25519-private.pem");
    let p256 = include_str!("../../testdata/p256-private-sec1.pem");
    let p384 = include_str!("../../testdata/p384-private.pem");
    let keys = [
        ("RS256", rsa.as_str()),
        ("RS384", include_str!("../../testdata/rsa-private.pem")),
        (
            "RS512",
            include_str!("../../testdata/rsa-private-pkcs1.pem"),
        ),
        ("PS256", &rsa),
        ("ES256", p256),
        ("ES384", p384),
        ("EdDSA", ed25519),
    ];
    for (algorithm, key) in keys {
        let input = new_token(r#"{"sub":"値"}"#, algorithm, key).with("key_id", "a\"b");
        let report = create(input).unwrap();
        let token = report.first_text();
        let checked = read(token, key, DETECT);
        assert_eq!(notes(&checked)[0].0, Tone::Good, "{algorithm}");
        assert_eq!(checked.fact("Key ID"), Some("a\"b"));
        assert_eq!(checked.fact("Subject"), Some("値"));
        assert_eq!(checked.fact("Algorithm"), Some(algorithm));
    }
}

#[test]
fn a_new_token_gets_its_times() {
    let claims = r#"{"exp": 5, "id": 12345678901234567890123, "ratio": 1.0}"#;
    let input = new_token(claims, "HS256", EXAMPLE_SECRET).with_choice("expires", "hour");
    let report = create(input).unwrap();
    let checked = read(report.first_text(), EXAMPLE_SECRET, DETECT);
    assert_eq!(
        checked.first_text(),
        "{\n  \"exp\": 1767229200,\n  \"id\": 12345678901234567890123,\n  \"ratio\": 1.0,\n  \"iat\": 1767225600\n}"
    );
    assert_eq!(notes(&checked).len(), 1);
}

#[test]
fn a_short_secret_gets_a_warning() {
    let report = create(new_token("{}", "HS256", "secret")).unwrap();
    let texts = notes(&report);
    assert_eq!(texts[0].0, Tone::Caution);
    assert!(texts[0].1.contains("6 bytes"), "{}", texts[0].1);
    assert!(texts[0].1.contains("32 bytes"), "{}", texts[0].1);
}

#[test]
fn a_token_needs_claims_and_a_private_key() {
    let problem = |claims, algorithm, key| create(new_token(claims, algorithm, key)).unwrap_err();
    let wrong = problem("{\"a\": 1,\n \"b\": x}", "HS256", "secret");
    assert_eq!(wrong.field, Some("source"));
    assert_eq!(wrong.place, Some(15..16));
    assert!(problem("[]", "HS256", "a").message.contains("object"));
    let twice = problem(r#"{"a":1,"a":2}"#, "HS256", "a");
    assert_eq!(twice.message, "The claim \"a\" occurs twice.");
    let public = include_str!("../../testdata/p256-public.pem");
    let private = include_str!("../../testdata/p256-private.pem");
    assert!(
        problem("{}", "ES256", public)
            .message
            .contains("public key")
    );
    for (algorithm, key) in [
        ("ES384", private),
        ("HS256", private),
        ("RS256", "secret"),
        ("EdDSA", private),
        ("RS256", "-----BEGIN"),
    ] {
        let problem = problem("{}", algorithm, key);
        assert_eq!(problem.field, Some("key"), "{algorithm}");
        assert!(!problem.message.contains("secret text"), "{algorithm}");
    }
}

#[test]
fn a_long_token_stays_readable() {
    // The indentation of nested lists would need more than a gigabyte.
    let row = "0,".repeat(400_000);
    let nested = format!("{}{row}0{}", "[".repeat(120), "]".repeat(120));
    let payload = format!("{{\"a\":{nested}}}");
    let start = std::time::Instant::now();
    let report = read(&token(r#"{"alg":"HS256"}"#, &payload), "", DETECT);
    assert_eq!(report.first_text(), payload);
    assert!(start.elapsed().as_secs() < 10);
}

#[test]
fn the_start_page_knows_the_state_of_a_token() {
    let recognize = |text: &str| Jwt.recognize(Clip::Text(text));
    let found = recognize(EXAMPLE_TOKEN).unwrap();
    assert_eq!(found.confidence, Confidence::Certain);
    assert!(found.description.starts_with("JSON Web Token, expires in "));
    assert_eq!(found.input.mode(), READ);
    assert_eq!(found.input.text("source"), EXAMPLE_TOKEN);
    let (_, _, old) = rfc_examples().remove(0);
    let found = recognize(&format!("Bearer {old}")).unwrap();
    assert!(
        found.description.ends_with("years ago"),
        "{}",
        found.description
    );
    let found = recognize(HS384).unwrap();
    assert_eq!(
        found.description,
        "JSON Web Token without an expiration time"
    );
    for text in [
        "eyJ",
        "ey.ey.ey",
        "a.b.c",
        "eyJhbGciOiJIUzI1NiJ9.e30",
        "eyJh.e30.a",
    ] {
        assert_eq!(recognize(text), None, "{text}");
    }
    let start = std::time::Instant::now();
    recognize(&format!("ey{}", "a".repeat(10_000_000)));
    assert!(start.elapsed().as_millis() < 100);
}

#[test]
fn the_examples_are_valid() {
    let report = testing::run(&Jwt, Jwt.example(READ).unwrap()).unwrap();
    assert_eq!(notes(&report), [(Tone::Good, "The signature is valid.")]);
    let report = testing::run(&Jwt, Jwt.example(CREATE).unwrap()).unwrap();
    assert_eq!(notes(&report), []);
}

// `openssl` and `ssh-keygen` wrote the public keys of the private keys for the tests.
const RSA_PRIVATE: &str = include_str!("../../testdata/rsa-private.pem");
const RSA_PUBLIC: &str = include_str!("../../testdata/rsa-public.pem");
const RSA_PUBLIC_PKCS1: &str = include_str!("../../testdata/rsa-public-pkcs1.pem");
const RSA_SSH: &str = include_str!("../../testdata/rsa-public.ssh");
/// Keys of the types ECDSA and Ed25519, and the same keys on a security key.
const SSH_KEYS: &str = include_str!("../../testdata/public-keys.ssh");
const SECP256K1: &str = include_str!("../../testdata/secp256k1-public.pem");

/// Returns the lines of a PEM text without the first one and the last one.
fn body(pem: &str) -> String {
    let lines: Vec<_> = pem.lines().collect();
    lines[1..lines.len() - 1].join("\n")
}

/// Returns a token with the signature HS256 for a secret. Another test compares the HMAC
/// with Python.
fn signed_with(secret: &[u8]) -> String {
    let start = "eyJhbGciOiJIUzI1NiJ9.eyJhIjoxfQ";
    let signature = crate::keys::hmac(crate::keys::Hash::Sha256, secret, start.as_bytes());
    let signature = data_encoding::BASE64URL_NOPAD.encode(&signature);
    format!("{start}.{signature}")
}

#[test]
fn a_public_key_without_a_frame_is_never_a_secret() {
    let certificate = include_str!("../../testdata/certificates/root.pem");
    let url = |text: &str| {
        text.replace('+', "-")
            .replace('/', "_")
            .replace(['\n', '='], "")
    };
    let jwk = rfc_examples()[1].1.clone();
    let jwk = format!(r#"{{"kty":"RSA","n":{},"e":{}}}"#, jwk["n"], jwk["e"]);
    let mut keys = vec![
        format!("restrict {RSA_SSH}"),
        format!("\u{feff}{jwk}"),
        format!("[{jwk}]"),
        data_encoding::BASE64.encode(RSA_PUBLIC.as_bytes()),
        data_encoding::BASE64.encode(RSA_SSH.as_bytes()),
        RSA_SSH.split(' ').nth(1).unwrap().to_owned(),
    ];
    for pem in [RSA_PUBLIC, RSA_PUBLIC_PKCS1, certificate, SECP256K1] {
        keys.extend([body(pem), body(pem).replace('\n', ""), url(&body(pem))]);
        keys.push(body(pem).replace('\n', "\r\n"));
    }
    keys.push(RSA_SSH.to_owned());
    keys.extend(SSH_KEYS.lines().map(str::to_owned));
    for key in &keys {
        let texts = [key.as_bytes(), key.trim_end().as_bytes()].map(<[u8]>::to_vec);
        let decoded = [
            crate::bytes::from_base64(key),
            crate::bytes::from_base64url(key),
        ];
        for secret in texts.into_iter().chain(decoded.into_iter().flatten()) {
            let token = signed_with(&secret);
            for form in [DETECT, TEXT, BASE64, BASE64_URL] {
                let report = read(&token, key, form);
                let (tone, text) = notes(&report)[0];
                assert_eq!(tone, Tone::Bad, "{form}: {key}");
                assert!(text.contains("not checked"), "{form}: {key}: {text}");
            }
        }
    }
    let report = read(&signed_with(b"a"), &body(RSA_PUBLIC), DETECT);
    assert_eq!(
        notes(&report)[0].1,
        "The signature is not checked. The token uses HS256, which needs a shared secret, but the key is a public key (RSA, 2048 bits). An attacker can use the text of a public key as the secret."
    );
    // A new token does not accept the key either.
    let input = new_token("{}", "HS256", RSA_SSH);
    assert!(create(input).unwrap_err().message.contains("public key"));

    // Texts with a similar start are secrets.
    for secret in [
        "ssh-rsa",
        "ssh-secret of a team",
        "sk-1234567890",
        "MIIB",
        "[1]",
    ] {
        let report = read(&signed_with(secret.as_bytes()), secret, DETECT);
        assert_eq!(notes(&report)[0].0, Tone::Good, "{secret}");
    }
}

#[test]
fn a_public_key_without_a_frame_checks_a_signature() {
    let token = |algorithm, key| {
        let report = create(new_token("{}", algorithm, key)).unwrap();
        report.first_text().to_owned()
    };
    let rs256 = token("RS256", RSA_PRIVATE);
    for key in [&body(RSA_PUBLIC), &body(RSA_PUBLIC_PKCS1), RSA_SSH] {
        assert_eq!(notes(&read(&rs256, key, DETECT))[0].0, Tone::Good, "{key}");
    }
    let es256 = token("ES256", include_str!("../../testdata/p256-private.pem"));
    for index in [0, 3] {
        let key = SSH_KEYS.lines().nth(index).unwrap();
        assert_eq!(notes(&read(&es256, key, DETECT))[0].0, Tone::Good, "{key}");
    }
}

#[test]
fn a_key_for_another_method_names_both_methods() {
    let (_, mut key, token) = rfc_examples().remove(1);
    key["alg"] = "RS512".into();
    let report = read(&token, &key.to_string(), DETECT);
    assert_eq!(
        notes(&report)[0],
        (
            Tone::Bad,
            "The signature is not checked. The token uses RS256, but the value alg of the key permits only RS512."
        )
    );
}

#[test]
fn a_time_has_seconds_until_the_year_9999() {
    // `date -u -r 253402300799` prints `Fri Dec 31 23:59:59 UTC 9999`.
    let report = |second: &str| {
        let payload = format!("{{\"exp\":{second}}}");
        read(&token(r#"{"alg":"HS256"}"#, &payload), "", DETECT)
    };
    for second in ["253402300799", "253402300799.5"] {
        let last = report(second);
        assert_eq!(notes(&last).len(), 1);
        assert_eq!(last.fact("Expires"), Some("9999-12-31 23:59:59 +00:00"));
    }
    let next = report("253402300800");
    assert!(notes(&next)[1].1.contains("milliseconds"));
}

#[test]
fn the_debug_output_contains_no_secret() {
    let key = Key::Secret(b"hunter2".to_vec());
    assert_eq!(format!("{key:?}"), "Secret(7 bytes)");
    let block = pem::blocks(RSA_PRIVATE).remove(0);
    let output = format!("{block:?}");
    assert!(
        output.contains("PRIVATE KEY") && !output.contains("48, 130"),
        "{output}"
    );
    let token = token::Token::read(HS384).unwrap();
    let output = format!("{token:?}");
    assert!(
        !output.contains("eyJhIjoxfQ") && !output.contains("157, 17"),
        "{output}"
    );
}

#[test]
fn a_new_token_is_hidden() {
    let report = create(new_token("{}", "HS256", EXAMPLE_SECRET)).unwrap();
    assert!(text(&report, "Token").is_secret);
}
