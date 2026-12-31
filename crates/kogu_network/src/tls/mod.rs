//! The tool that checks the certificate of a server.

mod result;
#[cfg(test)]
mod tests;

use std::{
    net::{IpAddr, SocketAddr},
    sync::Arc,
    time::{Duration, SystemTime},
};

use kogu_tool::{Control, Field, Group, Info, Input, Problem, Report, Tool, Trigger};
use rustls::pki_types::ServerName;
use tokio::io::AsyncWriteExt as _;
use url::Url;

use crate::{
    connect::{self, Endpoint},
    runtime::{self, Deadline},
    trust::{self, AcceptAll, Presented, Verifier},
};

static INFO: Info = Info {
    id: "tls",
    name: "TLS Certificate",
    summary: "Check the certificate of a server",
    group: Group::Network,
    keywords: &[
        "ssl", "https", "x509", "expiry", "chain", "openssl", "s_client", "cipher",
    ],
    icon: "shield-check",
    contacts: Some(
        "Kogu contacts the server after a click on Check, and sends no request. macOS can contact the authority of the certificate.",
    ),
};

/// The usual port of HTTPS.
const PORT: u16 = 443;
/// The time for the connection and the handshake. Other tools for connections use the same
/// limit.
const LIMIT: Duration = Duration::from_secs(30);
/// The offered protocols. Without an offer, the result could not show the selection.
const PROTOCOLS: &[&str] = &["h2", "http/1.1"];

/// Checks the certificate of a server.
#[derive(Debug)]
pub struct Tls;

impl Tool for Tls {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn fields(&self, _: &Input) -> Vec<Field> {
        vec![
            Field::line("source", "Server").hint("example.com or example.com:8443"),
            Field::line("name", "Host name")
                .hint("The name of the server")
                .optional(),
        ]
    }

    fn trigger(&self, _: &Input) -> Trigger {
        Trigger::Request { label: "Check" }
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        check(input, trust::system()?, SystemTime::now(), control)
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        Some(Input::new(mode).with("source", "example.com"))
    }
}

/// Checks the certificate of a server at the time `now`.
fn check(
    input: &Input,
    verifier: Verifier,
    now: SystemTime,
    control: &Control,
) -> Result<Report, Problem> {
    let target = Target::read(input)?;
    runtime::run(control, async {
        let handshake = shake_hands(&target).await?;
        // macOS can wait for an answer of the authority. Another thread waits, so that the
        // user can cancel the tool.
        tokio::task::spawn_blocking(move || result::report(&target, &handshake, &verifier, now))
            .await
            .map_err(|error| {
                Problem::new(format!("Kogu could not check the certificate. {error}."))
            })
    })
}

/// The server, and the name that its certificate must contain.
#[derive(Debug)]
struct Target {
    endpoint: Endpoint,
    name: String,
}

impl Target {
    /// Reads the fields.
    fn read(input: &Input) -> Result<Self, Problem> {
        let endpoint = server(input.text("source")).ok_or_else(|| {
            Problem::new("The text is not the address of a server.")
                .hint("Type a name such as example.com or example.com:8443, or a URL.")
                .in_field("source")
        })?;
        let name = input.text("name").trim();
        let name = if name.is_empty() {
            endpoint.host.clone()
        } else {
            other_name(name).ok_or_else(|| {
                Problem::new("The text is not a host name.")
                    .hint("Type a name such as www.example.com, without a port.")
                    .in_field("name")
            })?
        };
        Ok(Self { endpoint, name })
    }
}

/// Reads a name, an address, or a URL, with an optional port.
fn server(text: &str) -> Option<Endpoint> {
    let text = text.trim();
    // An IPv6 address without brackets has no port.
    let url = if text
        .parse::<IpAddr>()
        .is_ok_and(|address| address.is_ipv6())
    {
        format!("https://[{text}]")
    } else {
        // The scheme has no effect on TLS. HTTPS also makes the URL parser encode the name.
        let rest = text.split_once("://").map_or(text, |(_, rest)| rest);
        format!("https://{rest}")
    };
    let endpoint = Endpoint::of(&Url::parse(&url).ok()?, PORT)?;
    ServerName::try_from(endpoint.host.as_str()).ok()?;
    Some(endpoint)
}

/// Reads a name or an address without a port.
fn other_name(text: &str) -> Option<String> {
    let has_other_parts = text.contains(['/', '@', '?', '#']);
    let is_address = text.parse::<IpAddr>().is_ok();
    if has_other_parts || (text.contains(':') && !is_address) {
        return None;
    }
    server(text).map(|endpoint| endpoint.host)
}

/// The result of a handshake.
#[derive(Debug)]
struct Handshake {
    address: SocketAddr,
    /// The certificates and the OCSP response of the server.
    presented: Presented,
    /// The selection of the server, or the reason why the handshake did not end.
    session: Result<Session, Problem>,
}

/// The selection of the server.
#[derive(Debug)]
struct Session {
    version: Option<String>,
    cipher: Option<String>,
    protocol: Option<String>,
    duration: Duration,
}

/// Performs a handshake that accepts all certificates, and closes the connection.
///
/// # Errors
///
/// Returns a problem if the server sends no certificate.
async fn shake_hands(target: &Target) -> Result<Handshake, Problem> {
    let deadline = Deadline::new(LIMIT);
    let Target { endpoint, name } = target;
    let opened = connect::open(endpoint, deadline).await?;
    let verifier = Arc::new(AcceptAll::new());
    let secured = connect::secure(
        opened.stream,
        endpoint,
        name,
        verifier.clone(),
        PROTOCOLS,
        deadline,
    );
    let session = match secured.await {
        Ok((mut stream, duration)) => {
            // The end of the connection contains no data. A failure has no effect on the result.
            let _ = deadline
                .wait("close the connection", stream.shutdown())
                .await;
            let connection = stream.get_ref().1;
            let protocol = connection.alpn_protocol();
            Ok(Session {
                version: connection.protocol_version().map(connect::version_name),
                cipher: connection
                    .negotiated_cipher_suite()
                    .map(|cipher| cipher_name(cipher.suite())),
                protocol: protocol.map(|name| String::from_utf8_lossy(name).into_owned()),
                duration,
            })
        }
        Err(problem) => Err(problem),
    };
    let presented = verifier.presented();
    match session {
        Err(problem) if presented.chain.is_empty() => Err(problem),
        session => Ok(Handshake {
            address: opened.address,
            presented,
            session,
        }),
    }
}

/// Returns the name of a cipher suite in the list of IANA.
fn cipher_name(suite: rustls::CipherSuite) -> String {
    // `rustls` writes the version into the names for TLS 1.3.
    format!("{suite:?}").replacen("TLS13_", "TLS_", 1)
}
