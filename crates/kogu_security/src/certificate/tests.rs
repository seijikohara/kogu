use std::{path::Path, time::Duration};

use kogu_tool::{Confidence, Part, Start, Tree, TreeNode};

use super::*;

// `openssl` 3.6 created the files. The printed values come from `/usr/bin/openssl` with
// the commands `x509`, `req`, and `crl`.
const ROOT: &str = include_str!("../../testdata/certificates/root.pem");
const INTER: &str = include_str!("../../testdata/certificates/inter.pem");
const LEAF: &str = include_str!("../../testdata/certificates/leaf.pem");
/// A certificate with the name of `INTER` and with another key.
const IMPOSTOR: &str = include_str!("../../testdata/certificates/impostor.pem");
const WEAK: &str = include_str!("../../testdata/certificates/weak.pem");
const REQUEST: &str = include_str!("../../testdata/certificates/request.pem");
const CRL: &str = include_str!("../../testdata/certificates/crl.pem");

/// 1 February 2026, 00:00:00 UTC. `date -u -r 1769904000` prints the date.
const NOW: i64 = 1_769_904_000;
const DAY: i64 = 86_400;

fn at(source: &str, second: i64) -> Report {
    let input = Input::new("").with("source", source);
    read(
        input.content("source"),
        &Clock::fixed(second),
        &Control::default(),
    )
    .unwrap()
}

fn problem(source: &str) -> Problem {
    let input = Input::new("").with("source", source);
    let clock = Clock::fixed(NOW);
    read(input.content("source"), &clock, &Control::default()).unwrap_err()
}

fn notes(report: &Report) -> Vec<(Tone, &str)> {
    let notes = report.parts.iter().filter_map(|part| match part {
        Part::Note(note) => Some((note.tone, note.text.as_str())),
        _ => None,
    });
    notes.collect()
}

fn extensions(report: &Report) -> &Tree {
    let tree = report.parts.iter().find_map(|part| match part {
        Part::Tree(tree) => Some(tree),
        _ => None,
    });
    tree.unwrap()
}

fn node<'a>(tree: &'a Tree, label: &str) -> &'a TreeNode {
    let node = tree.roots.iter().find(|node| node.label == label);
    node.unwrap_or_else(|| panic!("{label}: {tree:?}"))
}

#[test]
fn a_certificate_shows_its_values() {
    let report = at(LEAF, NOW);
    assert_eq!(
        notes(&report),
        [(
            Tone::Good,
            "The certificate is in its validity period. It expires in 59 days."
        )]
    );
    let fact = |name| report.fact(name).unwrap();
    assert_eq!(
        fact("Subject"),
        "C=JP, O=株式会社 Example, CN=www.example.com"
    );
    assert_eq!(
        fact("Issuer"),
        "C=JP, O=Example Trust, CN=Example Intermediate"
    );
    assert_eq!(fact("Valid from"), "2026-01-01 00:00:00 +00:00");
    assert_eq!(fact("Valid until"), "2026-04-01 00:00:00 +00:00");
    assert_eq!(fact("Serial number"), "0F:3A:9C:11:77:E0:55:4B");
    assert_eq!(fact("Public key"), "Elliptic curve P-256");
    assert_eq!(fact("Signature method"), "ECDSA with SHA-384");
    assert_eq!(fact("Certificate authority"), "No");
    assert_eq!(fact("Key usage"), "Digital signature");
    assert_eq!(
        fact("Purposes"),
        "Server authentication, Client authentication"
    );
    assert_eq!(
        fact("Host names"),
        "www.example.com, *.shop.example.com, 192.0.2.10, 2001:db8::10"
    );
    assert_eq!(
        fact("SHA-256 fingerprint"),
        "2D:88:B4:F8:E3:5B:8C:0C:97:4F:FA:05:F8:0C:AF:02:71:C1:D0:68:33:69:D4:3B:76:DF:C5:2C:A8:BD:AC:4C"
    );
    assert_eq!(
        fact("SHA-1 fingerprint"),
        "1E:43:4B:08:92:CB:F7:90:AF:44:38:7D:B2:7D:0D:21:DB:B7:BD:F6"
    );
    assert_eq!(
        fact("Public key SHA-256"),
        "VAtqBAlaRqtTD8+TOhQD/T/mB+OPj9Dm9SRQHWPHZvc="
    );
}

#[test]
fn the_extensions_are_a_tree() {
    let report = at(LEAF, NOW);
    let tree = extensions(&report);
    assert_eq!(node(tree, "Key usage").detail, "Critical");
    let names = node(tree, "Subject alternative names");
    let names: Vec<_> = names
        .children
        .iter()
        .map(|node| (node.label.as_str(), node.detail.as_str()))
        .collect();
    assert_eq!(names[1], ("DNS", "*.shop.example.com"));
    assert_eq!(names[3], ("IP address", "2001:db8::10"));
    assert_eq!(names[4], ("Email", "admin@example.com"));
    assert_eq!(names[5], ("URI", "https://www.example.com/"));
    let access = node(tree, "Authority information access");
    assert_eq!(access.children[0].label, "OCSP");
    assert_eq!(access.children[0].detail, "http://ocsp.example.com/");
    let points = node(tree, "CRL distribution points");
    assert_eq!(
        points.children[0].detail,
        "http://crl.example.com/inter.crl"
    );
    let policy = &node(tree, "Certificate policies").children[0];
    assert_eq!(policy.label, "2.23.140.1.2.1");
    let key = &node(tree, "Subject key identifier").children[0];
    assert_eq!(
        key.label,
        "57:45:87:2A:C2:26:B0:EC:11:0D:48:EB:21:46:90:69:B6:B7:AF:04"
    );
    // The value is an ASN.1 text with the tag 0C and the length 14.
    let unknown = &node(tree, "1.2.3.4.5").children[0];
    assert!(
        unknown.label.starts_with("0C:14:41:6E"),
        "{}",
        unknown.label
    );

    let report = at(INTER, NOW);
    let tree = extensions(&report);
    let constraints = node(tree, "Name constraints");
    assert_eq!(constraints.children[0].label, "Permitted DNS");
    assert_eq!(constraints.children[0].detail, "example.com");
    assert_eq!(constraints.children[1].label, "Excluded IP address");
    assert_eq!(
        constraints.children[1].detail,
        "192.0.2.128/255.255.255.128"
    );
    assert_eq!(
        report.fact("Certificate authority"),
        Some("Yes, path length 0")
    );
}

#[test]
fn the_validity_depends_on_the_time() {
    let first = |second| {
        let report = at(LEAF, second);
        let (tone, text) = notes(&report)[0];
        (tone, text.to_owned())
    };
    // 1 January 2026 and 1 April 2026.
    let (start, end) = (1_767_225_600, 1_775_001_600);
    assert_eq!(
        first(start - 1),
        (
            Tone::Bad,
            "The certificate is not valid yet. It becomes valid in 1 second.".to_owned()
        )
    );
    assert_eq!(first(start).0, Tone::Good);
    assert_eq!(first(end - 31 * DAY).0, Tone::Good);
    assert_eq!(
        first(end - 12 * DAY),
        (
            Tone::Caution,
            "The certificate expires in 12 days.".to_owned()
        )
    );
    assert_eq!(first(end).0, Tone::Caution);
    assert_eq!(
        first(end + 3 * DAY),
        (Tone::Bad, "The certificate expired 3 days ago.".to_owned())
    );
}

#[test]
fn a_chain_has_correct_signatures() {
    let first = |sources: &[&str]| {
        let report = at(&sources.concat(), NOW);
        let (tone, text) = notes(&report)[0];
        (tone, text.to_owned())
    };
    assert_eq!(
        first(&[LEAF, INTER, ROOT]),
        (
            Tone::Good,
            "The 3 certificates form a chain up to the root certificate Example Root. All signatures are valid."
                .to_owned()
        )
    );
    assert_eq!(
        first(&[LEAF, INTER]),
        (
            Tone::Good,
            "The 2 certificates form a chain. All signatures are valid. The next issuer is Example Root."
                .to_owned()
        )
    );
    let (tone, text) = first(&[ROOT, LEAF, INTER]);
    assert_eq!(tone, Tone::Caution);
    assert!(text.contains("2, 3, 1"), "{text}");
    let (tone, text) = first(&[LEAF, IMPOSTOR, ROOT]);
    assert_eq!(tone, Tone::Bad);
    assert!(text.contains("certificate 1"), "{text}");
    let (tone, text) = first(&[LEAF, ROOT]);
    assert_eq!(tone, Tone::Caution);
    assert!(text.contains("Example Intermediate"), "{text}");
}

#[test]
fn weak_methods_get_a_warning() {
    let report = at(WEAK, NOW);
    let texts = notes(&report);
    assert_eq!(texts[0].0, Tone::Bad);
    assert!(texts[0].1.contains("expired 6 years ago"), "{}", texts[0].1);
    assert!(
        texts
            .iter()
            .any(|(tone, text)| *tone == Tone::Bad && text.contains("1024 bits"))
    );
    assert_eq!(report.fact("Public key"), Some("RSA, 1024 bits"));
    assert_eq!(report.fact("Signature method"), Some("RSA with SHA-1"));
    assert_eq!(
        report.fact("SHA-1 fingerprint"),
        Some("F5:0F:75:EF:15:B5:50:8E:22:BB:F8:DB:88:1B:6A:E8:68:8C:5C:21")
    );
    // An issuer does not verify its own signature, so SHA-1 is only a risk for others.
    assert!(!texts.iter().any(|(_, text)| text.contains("SHA-1")));
}

#[test]
fn a_certificate_can_have_each_modern_signature() {
    for (file, method, key) in [
        (
            include_str!("../../testdata/certificates/pss.pem"),
            "RSA-PSS with SHA-256",
            "RSA, 2048 bits",
        ),
        (
            include_str!("../../testdata/certificates/p521.pem"),
            "ECDSA with SHA-256",
            "Elliptic curve P-521",
        ),
        (
            include_str!("../../testdata/certificates/ed25519.pem"),
            "Ed25519",
            "Ed25519",
        ),
        (ROOT, "RSA with SHA-256", "RSA, 2048 bits"),
        (WEAK, "RSA with SHA-1", "RSA, 1024 bits"),
    ] {
        let report = at(file, NOW);
        assert_eq!(report.fact("Signature method"), Some(method));
        assert_eq!(report.fact("Public key"), Some(key));
        let der = pem::blocks(file).remove(0).content.unwrap();
        let (_, certificate) = X509Certificate::from_der(&der).unwrap();
        let result = method::check(
            &certificate.signature_algorithm,
            certificate.tbs_certificate.as_ref(),
            &certificate.signature_value.data,
            certificate.public_key(),
        );
        assert_eq!(result, method::Check::Valid, "{method}");
        let result = method::check(
            &certificate.signature_algorithm,
            b"another text",
            &certificate.signature_value.data,
            certificate.public_key(),
        );
        assert_eq!(result, method::Check::Wrong, "{method}");
    }
}

#[test]
fn a_request_shows_its_names() {
    let report = at(REQUEST, NOW);
    assert_eq!(notes(&report)[0].0, Tone::Good);
    assert_eq!(report.fact("Subject"), Some("CN=new.example.com"));
    assert_eq!(report.fact("Host names"), Some("new.example.com"));
    assert_eq!(report.fact("Public key"), Some("Elliptic curve P-256"));
    assert_eq!(node(extensions(&report), "Key usage").children.len(), 1);
}

#[test]
fn a_revocation_list_is_a_table() {
    // The next list was due on 5 March 2026.
    let report = at(CRL, NOW + 3 * DAY);
    assert_eq!(
        notes(&report)[0],
        (
            Tone::Good,
            "The list is current. It contains 2 revoked certificates."
        )
    );
    assert_eq!(report.fact("CRL number"), Some("42"));
    let table = report.parts.iter().find_map(|part| match part {
        Part::Table(table) => Some(table),
        _ => None,
    });
    let rows = &table.unwrap().rows;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0][0].text, "10");
    assert_eq!(rows[1][0].text, "0F:3A:9C:11:77:E0:55:4B");
    assert_eq!(rows[1][1].text, "2026-02-01 00:00:00 +00:00");
    assert_eq!(rows[1][2].text, "Key compromise");
    let report = at(CRL, NOW + 60 * DAY);
    assert_eq!(notes(&report)[0].0, Tone::Caution);
}

#[test]
fn a_private_key_stays_hidden() {
    let key = include_str!("../../testdata/p256-private.pem");
    let report = at(&[LEAF, key].concat(), NOW);
    let (tone, text) = notes(&report)[1];
    assert_eq!(tone, Tone::Caution);
    assert!(text.contains("private key"), "{text}");
    let line = key.lines().nth(2).unwrap();
    assert!(!format!("{:?}", report.parts).contains(line));
    assert!(problem(key).message.contains("private key"));
}

#[test]
fn a_file_without_its_content_has_only_a_name() {
    let by_name = |name: &str| {
        let clock = Clock::fixed(NOW);
        recognize::describe_file(Path::new(name), Start::CloudOnly, &clock)
    };
    assert_eq!(by_name("/a/leaf.CRT").unwrap(), "Certificate file");
    assert_eq!(by_name("/a/leaf.pem").unwrap(), "PEM file");
    assert_eq!(by_name("/a/leaf.csr").unwrap(), "Certificate request file");
    assert_eq!(by_name("/a/leaf.txt"), None);
}

#[test]
fn a_certificate_can_be_der_or_base64() {
    let der = pem::blocks(LEAF).remove(0).content.unwrap();
    let base64 = data_encoding::BASE64_MIME.encode(&der);
    let expected = at(LEAF, NOW);
    assert_eq!(at(&base64, NOW), expected);
    assert_eq!(at(&bytes::hex_with_colons(&der), NOW), expected);
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("leaf.cer");
    std::fs::write(&path, &der).unwrap();
    let input = Input::new("").with("source", vec![path.clone()]);
    let clock = Clock::fixed(NOW);
    let report = read(input.content("source"), &clock, &Control::default());
    assert_eq!(report.unwrap(), expected);
    let found = Certificate.recognize(Clip::Paths(&[path])).unwrap();
    assert_eq!(found.confidence, Confidence::Likely);

    let files: Vec<_> = expected
        .parts
        .iter()
        .filter_map(|part| match part {
            Part::Download(file) => Some(file),
            _ => None,
        })
        .collect();
    assert_eq!(files[0].file_name, "www.example.com.der");
    assert_eq!(files[0].content.as_ref(), der);
    assert_eq!(files[1].file_name, "www.example.com.pem");
    assert_eq!(files[1].content.as_ref(), LEAF.as_bytes());
}

#[test]
fn a_wrong_text_has_a_problem() {
    assert_eq!(problem("hello").field, Some("source"));
    let text = "a\n-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----";
    assert_eq!(problem(text).place, Some(2..text.len()));
    let short = &LEAF[..LEAF.len() - 40];
    assert_eq!(problem(short).place.map(|place| place.start), Some(0));
    let public = include_str!("../../testdata/p256-public.pem");
    assert!(problem(public).message.contains("PUBLIC KEY"));
    // One damaged block does not hide the others.
    let report = at(&format!("{LEAF}{text}"), NOW);
    let bad = notes(&report);
    assert!(
        bad.iter()
            .any(|(tone, text)| *tone == Tone::Bad && text.contains("block 2"))
    );
    for bytes in [&[0x30][..], &[0x30, 0x82, 0xFF, 0xFF], &[0xFF; 40]] {
        problem(&data_encoding::BASE64.encode(bytes));
    }
}

#[test]
fn a_damaged_certificate_never_stops_the_tool() {
    let der = pem::blocks(LEAF).remove(0).content.unwrap();
    for index in 0..der.len() {
        let mut damaged = der.clone();
        damaged[index] ^= 0x55;
        describe(
            &[&damaged, &damaged[..index]],
            &Clock::fixed(NOW),
            &Control::default(),
        )
        .unwrap();
    }
}

#[test]
fn a_large_bundle_is_a_table() {
    let report = at(&LEAF.repeat(DETAILS_LIMIT + 1), NOW);
    let tables = report.parts.iter().filter_map(|part| match part {
        Part::Table(table) => Some(table.rows.len()),
        _ => None,
    });
    assert_eq!(tables.collect::<Vec<_>>(), [DETAILS_LIMIT + 1]);
    let details = report
        .parts
        .iter()
        .filter(|part| matches!(part, Part::Tree(_)));
    assert_eq!(details.count(), DETAILS_LIMIT);
}

#[test]
fn another_crate_gives_the_bytes_of_a_chain() {
    let ders: Vec<_> = [LEAF, INTER, ROOT]
        .map(|text| pem::blocks(text).remove(0).content.unwrap())
        .to_vec();
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(NOW.unsigned_abs());
    let report = certificate_report(&ders, now);
    assert_eq!(notes(&report)[0].0, Tone::Good);
    assert_eq!(
        report.fact("Serial number"),
        Some("0F:3A:9C:11:77:E0:55:4B")
    );
    let report = certificate_report(&[b"damaged"], now);
    assert_eq!(notes(&report)[0].0, Tone::Bad);
    assert_eq!(certificate_report::<Vec<u8>>(&[], now), Report::new());
}

#[test]
fn the_start_page_names_the_certificate() {
    let recognize = |text: &str| Certificate.recognize(Clip::Text(text.trim()));
    let found = recognize(EXAMPLE).unwrap();
    assert_eq!(found.confidence, Confidence::Certain);
    assert!(
        found
            .description
            .starts_with("2 certificates, the first for www.example.com, expires in "),
        "{}",
        found.description
    );
    let expired = recognize::recognize(Clip::Text(WEAK), &Clock::fixed(NOW)).unwrap();
    assert_eq!(
        expired.description,
        "Certificate for old.example.com, expired 6 years ago"
    );
    assert_eq!(
        recognize(REQUEST).unwrap().description,
        "Certificate request for new.example.com"
    );
    assert_eq!(
        recognize(CRL).unwrap().description,
        "Certificate revocation list of Example Intermediate"
    );
    let inside = format!("depth=0\n{LEAF}");
    assert_eq!(recognize(&inside).unwrap().confidence, Confidence::Likely);
    for text in [
        include_str!("../../testdata/p256-private.pem"),
        "-----BEGIN CERTIFICATE-----",
        "certificate",
    ] {
        assert!(recognize(text).is_none(), "{text}");
    }
}

/// Returns the DER form of the first block.
fn der(source: &str) -> Vec<u8> {
    pem::blocks(source).remove(0).content.unwrap()
}

/// Returns a copy of `ROOT` with another text at the place of `old`.
fn changed_root(old: &[u8], new: &[u8]) -> String {
    let mut der = der(ROOT);
    let start = der.windows(old.len()).rposition(|part| part == old);
    let start = start.unwrap();
    der[start..start + new.len()].copy_from_slice(new);
    pem::write("CERTIFICATE", &der)
}

/// `openssl verify -check_ss_sig` accepts `ROOT`, and rejects both changed certificates.
#[test]
fn a_changed_root_certificate_has_a_wrong_signature() {
    let mut damaged = der(ROOT);
    *damaged.last_mut().unwrap() ^= 1;
    let damaged = pem::write("CERTIFICATE", &damaged);
    // The end of the validity changes from 2036 to 2049.
    let longer = changed_root(b"\x17\x0d360101", b"\x17\x0d490101");
    assert!(
        at(&longer, NOW)
            .fact("Valid until")
            .unwrap()
            .starts_with("2049")
    );
    for root in [damaged.as_str(), &longer] {
        for source in [
            [LEAF, INTER, root].concat(),
            [root, LEAF, INTER].concat(),
            [LEAF, root].concat(),
            [root, root].concat(),
        ] {
            let report = at(&source, NOW);
            let (tone, text) = notes(&report)[0];
            assert_eq!(tone, Tone::Bad, "{text}");
            assert!(text.contains("its own key"), "{text}");
        }
        // One certificate has no chain, but its signature is still wrong.
        let report = at(root, NOW);
        assert_eq!(
            notes(&report)[0],
            (
                Tone::Bad,
                "The certificate has its own name as the issuer, but its signature does not belong to its own key."
            )
        );
        let report = certificate_report(&[der(root)], SystemTime::UNIX_EPOCH);
        assert_eq!(notes(&report)[0].0, Tone::Bad);
    }
    assert_eq!(notes(&at(ROOT, NOW)).len(), 1);
}

/// `openssl` signed the root certificate with SHA-224, which the tool does not know.
#[test]
fn a_root_certificate_can_have_an_unknown_method() {
    let source = include_str!("../../testdata/certificates/chain-unknown-root.pem");
    let report = at(source, NOW);
    assert_eq!(
        notes(&report)[0],
        (
            Tone::Caution,
            "The 2 certificates form a chain up to the root certificate Test Root. The tool cannot check the signature of the root certificate with the method ECDSA with SHA-224."
        )
    );
    let root = pem::blocks(source).remove(1).content.unwrap();
    let report = at(&pem::write("CERTIFICATE", &root), NOW);
    assert_eq!(
        notes(&report)[0],
        (
            Tone::Caution,
            "The tool cannot check the signature of the certificate with the method ECDSA with SHA-224."
        )
    );
}

/// `openssl verify` rejects the first two chains with `invalid CA certificate`, and the
/// third one with `key usage does not include certificate signing`. It accepts the root
/// certificate of version 1, and rejects the intermediate one with `invalid CA certificate`.
#[test]
fn an_issuer_must_be_an_authority() {
    let first = |source| {
        let report = at(source, NOW);
        let (tone, text) = notes(&report)[0];
        (tone, text.to_owned())
    };
    let start = "The 3 certificates form a chain up to the root certificate Test Root. All signatures are valid.";
    let no_authority = format!(
        "{start} Certificate 2 (Test Intermediate) is not a certificate authority, so it must not sign other certificates."
    );
    for source in [
        include_str!("../../testdata/certificates/chain-no-authority.pem"),
        include_str!("../../testdata/certificates/chain-no-constraints.pem"),
    ] {
        assert_eq!(first(source), (Tone::Caution, no_authority.clone()));
    }
    let source = include_str!("../../testdata/certificates/chain-no-usage.pem");
    let no_usage = format!(
        "{start} The key usage of certificate 2 (Test Intermediate) does not permit it to sign other certificates."
    );
    assert_eq!(first(source), (Tone::Caution, no_usage));
    let source = include_str!("../../testdata/certificates/chain-version-1.pem");
    assert_eq!(first(source).0, Tone::Good);

    let source = include_str!("../../testdata/certificates/chain-version-1-intermediate.pem");
    let old = "(Test Intermediate) has version 1, which cannot contain the permission to sign other certificates.";
    assert_eq!(
        first(source),
        (Tone::Caution, format!("{start} Certificate 2 {old}"))
    );
    // Only a root certificate is an exception, and not each last certificate.
    let blocks = pem::blocks(source).into_iter().take(2);
    let blocks: String = blocks
        .map(|block| pem::write("CERTIFICATE", &block.content.unwrap()))
        .collect();
    let (tone, text) = first(&blocks);
    assert_eq!(tone, Tone::Caution, "{text}");
    assert!(text.ends_with(old), "{text}");
}

/// RFC 5280, 4.1.2.5, defines the time 99991231235959Z for a certificate without an end.
#[test]
fn a_certificate_can_have_no_end() {
    const FOREVER: &str = include_str!("../../testdata/certificates/no-expiry.pem");
    let report = at(FOREVER, NOW);
    assert_eq!(
        notes(&report),
        [(
            Tone::Good,
            "The certificate is in its validity period. It has no expiry date."
        )]
    );
    assert_eq!(report.fact("Valid until"), Some("No expiry"));
    let found = Certificate.recognize(Clip::Text(FOREVER)).unwrap();
    assert_eq!(
        found.description,
        "Certificate for forever.example.com, without an expiry date"
    );
    let table = at(&FOREVER.repeat(DETAILS_LIMIT + 1), NOW);
    let table = table.parts.iter().find_map(|part| match part {
        Part::Table(table) => Some(table),
        _ => None,
    });
    assert_eq!(table.unwrap().rows[0][3].text, "No expiry");

    // One second less is a usual date, although the time library ends one day earlier.
    let mut other = der(FOREVER);
    let place = other
        .windows(15)
        .position(|part| part == b"99991231235959Z");
    other[place.unwrap() + 13] = b'8';
    let report = at(&pem::write("CERTIFICATE", &other), NOW);
    assert_eq!(
        report.fact("Valid until"),
        Some("9999-12-31 23:59:58 +00:00")
    );
}

/// `openssl ca -gencrl` created the first list. A script removed the field `nextUpdate`
/// from the second one, and `openssl dgst -sign` signed it.
#[test]
fn a_revocation_list_has_a_time() {
    let first = |source, second| {
        let report = at(source, second);
        let texts = notes(&report);
        assert_eq!(
            texts[1],
            (
                Tone::Plain,
                "The signature of the list is not checked, because the key of the issuer is not in the list."
            )
        );
        (texts[0].0, texts[0].1.to_owned())
    };
    let future = include_str!("../../testdata/certificates/crl-future.pem");
    assert_eq!(
        first(future, NOW),
        (
            Tone::Caution,
            "The list is not valid yet. It contains 0 revoked certificates. It becomes valid in 3 years.".to_owned()
        )
    );
    // 1 January 2030, 00:00:00 UTC. `date -u -r 1893456000` prints the date.
    assert_eq!(first(future, 1_893_456_000).0, Tone::Good);
    let no_next = include_str!("../../testdata/certificates/crl-no-next.pem");
    assert_eq!(
        first(no_next, NOW),
        (
            Tone::Caution,
            "The list does not say when the next list is due, so it can be out of date. It contains 0 revoked certificates.".to_owned()
        )
    );
    assert_eq!(
        first(CRL, NOW + 60 * DAY),
        (
            Tone::Caution,
            "The list is out of date. It contains 2 revoked certificates. The next list was due 28 days ago.".to_owned()
        )
    );
}
