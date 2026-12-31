use std::{
    io::{Read as _, Write as _},
    net::TcpListener,
    thread,
    time::{Duration, UNIX_EPOCH},
};

use kogu_tool::{Part, Tone, testing};
use rustls::ServerConfig;
use tokio_rustls::TlsAcceptor;

use super::*;
use crate::testing::Identity;

/// The end of the test certificates. `date -u -j -f "%Y-%m-%d %H:%M:%S" "2027-06-01
/// 00:00:00" +%s` prints the value in [`END_SECOND`].
const END: (i32, u8, u8) = (2027, 6, 1);
const END_SECOND: u64 = 1_811_808_000;
const DAY: u64 = 86_400;

/// Starts a server that performs one handshake. The thread returns the bytes that the
/// client sent after the handshake.
fn serve(settings: Arc<ServerConfig>) -> (u16, thread::JoinHandle<Option<Vec<u8>>>) {
    let runtime = runtime::runtime().unwrap();
    let address = "127.0.0.1:0";
    let listener = runtime
        .block_on(tokio::net::TcpListener::bind(address))
        .unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = thread::spawn(move || {
        runtime.block_on(async {
            let (stream, _) = listener.accept().await.unwrap();
            let mut stream = TlsAcceptor::from(settings).accept(stream).await.ok()?;
            let mut bytes = Vec::new();
            let read = tokio::io::AsyncReadExt::read_to_end(&mut stream, &mut bytes);
            read.await.unwrap();
            Some(bytes)
        })
    });
    (port, server)
}

/// Checks a server at a time relative to the end of its certificate.
fn check_at(
    identity: &Identity,
    input: Input,
    days_before_end: u64,
    is_trusted: bool,
) -> Result<Report, Problem> {
    let verifier = if is_trusted {
        trust::with_root(identity.root.clone())
    } else {
        trust::system().unwrap()
    };
    let now = UNIX_EPOCH + Duration::from_secs(END_SECOND - days_before_end * DAY);
    let input = testing::complete(&Tls, input);
    check(&input, verifier, now, &Control::default())
}

fn source(port: u16) -> Input {
    Input::new("").with("source", format!("localhost:{port}"))
}

fn notes(report: &Report) -> Vec<(Tone, &str)> {
    let notes = report.parts.iter().map_while(|part| match part {
        Part::Note(note) => Some((note.tone, note.text.as_str())),
        _ => None,
    });
    notes.collect()
}

#[test]
fn a_trusted_certificate_has_a_good_conclusion() {
    let identity = Identity::new(&["localhost"], END);
    let (port, server) = serve(identity.server(&["h2", "http/1.1"]));
    let report = check_at(&identity, source(port), 89, true).unwrap();
    assert_eq!(
        notes(&report),
        [(
            Tone::Good,
            "macOS trusts the certificate for localhost. The certificate expires in 89 days."
        )]
    );
    assert_eq!(report.fact("Version"), Some("TLS 1.3"));
    // RFC 8446 defines the names of the cipher suites for TLS 1.3.
    assert!(report.fact("Cipher suite").unwrap().starts_with("TLS_AES_"));
    assert_eq!(report.fact("Application protocol"), Some("h2"));
    assert_eq!(report.fact("OCSP response"), Some("None"));
    // The report of the certificate follows.
    assert_eq!(report.fact("Certificate authority"), Some("No"));
    // The tool closes the connection without data.
    assert_eq!(server.join().unwrap(), Some(Vec::new()));
}

#[test]
fn a_certificate_near_its_end_has_a_caution() {
    let identity = Identity::new(&["localhost"], END);
    for (days, tone) in [(31, Tone::Good), (30, Tone::Caution), (1, Tone::Caution)] {
        let (port, _) = serve(identity.server(&[]));
        let report = check_at(&identity, source(port), days, true).unwrap();
        assert_eq!(notes(&report)[0].0, tone, "{days}");
        assert_eq!(report.fact("Application protocol"), Some("None"));
        let end = if days == 1 { "in 24 hours." } else { "0 days." };
        let text = notes(&report)[0].1;
        assert!(days == 31 || text.ends_with(end), "{text}");
    }
}

#[test]
fn an_expired_certificate_keeps_its_content() {
    let identity = Identity::new(&["localhost"], END);
    let (port, _) = serve(identity.server(&[]));
    let verifier = trust::with_root(identity.root.clone());
    let now = UNIX_EPOCH + Duration::from_secs(END_SECOND + 3 * DAY);
    let input = testing::complete(&Tls, source(port));
    let report = check(&input, verifier, now, &Control::default()).unwrap();
    assert_eq!(
        notes(&report),
        [(Tone::Bad, "The certificate expired 3 days ago.")]
    );
    assert!(report.fact("Valid until").is_some());

    let (port, _) = serve(identity.server(&[]));
    let report = check_at(&identity, source(port), 367, true).unwrap();
    assert_eq!(
        notes(&report),
        [(
            Tone::Bad,
            "The certificate is not valid yet. It becomes valid in 2 days."
        )]
    );
}

#[test]
fn an_unknown_authority_keeps_the_content() {
    let identity = Identity::new(&["localhost"], END);
    let (port, server) = serve(identity.server(&[]));
    let report = check_at(&identity, source(port), 89, false).unwrap();
    let [(Tone::Bad, text)] = notes(&report)[..] else {
        panic!("{report:?}");
    };
    assert!(text.starts_with("macOS does not trust"), "{text}");
    assert_eq!(report.fact("Version"), Some("TLS 1.3"));
    assert!(report.fact("Valid until").is_some());
    assert_eq!(server.join().unwrap(), Some(Vec::new()));
}

#[test]
fn another_name_replaces_the_name_of_the_server() {
    let names = ["*.example.com", "example.com", "192.0.2.1"];
    let identity = Identity::new(&names, END);
    let (port, _) = serve(identity.server(&[]));
    let report = check_at(&identity, source(port), 89, true).unwrap();
    assert_eq!(
        notes(&report),
        [
            (
                Tone::Bad,
                "The certificate is not valid for localhost. It is valid for *.example.com, example.com, 192.0.2.1."
            ),
            (
                Tone::Plain,
                "macOS trusts the authority of the certificate."
            ),
        ]
    );
    for name in ["www.example.com", " EXAMPLE.com ", "192.0.2.1"] {
        let (port, _) = serve(identity.server(&[]));
        let report = check_at(&identity, source(port).with("name", name), 89, true).unwrap();
        assert_eq!(notes(&report)[0].0, Tone::Good, "{name}");
    }
}

#[test]
fn a_failed_handshake_still_shows_the_certificate() {
    let identity = Identity::new(&["localhost"], END);
    let (port, _) = serve(identity.server_for_clients_with_a_certificate());
    let report = check_at(&identity, source(port), 89, true).unwrap();
    let notes = notes(&report);
    assert_eq!(notes[0].0, Tone::Good);
    // The server sends one certificate, and another one signed it.
    assert_eq!(
        notes[1],
        (
            Tone::Caution,
            "The server sent no intermediate certificate. macOS found the issuer by itself, but other clients can reject the connection."
        )
    );
    assert_eq!(notes[2].0, Tone::Caution);
    assert!(
        notes[2].1.contains("refused the TLS connection"),
        "{notes:?}"
    );
    assert_eq!(report.fact("Version"), None);
    assert!(report.fact("Valid until").is_some());
}

#[test]
fn a_certificate_without_another_issuer_needs_no_intermediate_one() {
    let identity = Identity::self_signed("localhost", END);
    let (port, _) = serve(identity.server(&[]));
    let report = check_at(&identity, source(port), 89, true).unwrap();
    let [(Tone::Good, text)] = notes(&report)[..] else {
        panic!("{report:?}");
    };
    assert!(text.starts_with("macOS trusts"), "{text}");
    // Without the trust, the conclusion already contains the problem.
    let identity = Identity::new(&["localhost"], END);
    let (port, _) = serve(identity.server_without_root());
    let report = check_at(&identity, source(port), 89, false).unwrap();
    assert_eq!(notes(&report).len(), 1);
}

#[test]
fn a_server_without_tls_is_a_problem() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let _ = stream.read(&mut [0; 4096]);
        let _ = stream.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n");
    });
    let problem = testing::run(&Tls, source(port)).unwrap_err();
    assert_eq!(
        problem.message,
        format!("localhost:{port} did not answer with TLS.")
    );
}

#[test]
fn a_server_can_have_several_forms() {
    let target = |source: &str, name: &str| {
        let input = Input::new("").with("source", source).with("name", name);
        let target = Target::read(&input).unwrap();
        (target.endpoint.to_string(), target.name)
    };
    let example = |port: u16| (format!("example.com:{port}"), "example.com".to_owned());
    assert_eq!(target(" example.com ", ""), example(443));
    assert_eq!(target("example.com:8443", ""), example(8443));
    assert_eq!(
        target("https://user:key@example.com/a?b#c", ""),
        example(443)
    );
    assert_eq!(target("wss://example.com:8443/a", ""), example(8443));
    // An `http` URL has no port for TLS, so the usual port applies.
    assert_eq!(target("http://example.com/", ""), example(443));
    let address = |text: &str| (format!("[{text}]:443"), text.to_owned());
    assert_eq!(target("2001:db8::1", ""), address("2001:db8::1"));
    assert_eq!(target("[2001:db8::1]:443", ""), address("2001:db8::1"));
    assert_eq!(
        target("192.0.2.1:8443", "www.example.com"),
        ("192.0.2.1:8443".to_owned(), "www.example.com".to_owned())
    );
    // `python3 -c 'print("bücher".encode("idna"))'` prints `b'xn--bcher-kva'`.
    assert_eq!(target("bücher.example", "").1, "xn--bcher-kva.example");
}

#[test]
fn a_wrong_field_has_a_place() {
    let problem = |source: &str, name: &str| {
        let input = Input::new("").with("source", source).with("name", name);
        testing::run(&Tls, input).unwrap_err()
    };
    for text in ["example com", "example.com:99999", "https://", "a_b..c d"] {
        assert_eq!(problem(text, "").field, Some("source"), "{text}");
    }
    for text in ["www example", "example.com:443", "a/b"] {
        assert_eq!(problem("example.com", text).field, Some("name"), "{text}");
    }
}
