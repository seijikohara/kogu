//! Connections to a server, with and without TLS.

use std::{
    fmt,
    io::{self, ErrorKind},
    net::{IpAddr, SocketAddr},
    time::Duration,
};

use kogu_tool::Problem;
use rustls::{CertificateError, Error as TlsError, ProtocolVersion, pki_types::ServerName};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::TcpStream,
    task::JoinSet,
    time::Instant,
};
use tokio_rustls::{TlsConnector, client::TlsStream};
use url::Url;

use crate::{
    runtime::Deadline,
    trust::{self, Verifier},
};

/// The time before Kogu tries the next address of a server. RFC 8305 recommends the value,
/// because an address of IPv6 often has no route.
const NEXT_ADDRESS_DELAY: Duration = Duration::from_millis(250);

/// The number of headers in a message of HTTP/1.1. The default of `hyper` is 100, and some
/// servers send more.
pub const HEADERS_LIMIT: usize = 500;

/// A computer and a port.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    /// The name or the IP address, without brackets.
    pub host: String,
    /// The port.
    pub port: u16,
}

impl Endpoint {
    /// Returns the server of a URL. `default_port` applies to a scheme that has no port.
    pub fn of(url: &Url, default_port: u16) -> Option<Self> {
        let host = url.host_str()?;
        let host = host.trim_start_matches('[').trim_end_matches(']');
        Some(Self {
            host: host.to_owned(),
            port: url.port_or_known_default().unwrap_or(default_port),
        })
    }
}

impl fmt::Display for Endpoint {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { host, port } = self;
        if host.contains(':') {
            write!(formatter, "[{host}]:{port}")
        } else {
            write!(formatter, "{host}:{port}")
        }
    }
}

/// Bytes in both directions.
pub trait Transport: AsyncRead + AsyncWrite + Send + Unpin {}

impl<T: AsyncRead + AsyncWrite + Send + Unpin> Transport for T {}

/// An open connection without TLS.
#[derive(Debug)]
pub struct Opened {
    /// The connection.
    pub stream: TcpStream,
    /// The address of the server.
    pub address: SocketAddr,
    /// The time for the address of the name. `None` if the host is an IP address.
    pub lookup: Option<Duration>,
    /// The time for the connection.
    pub connect: Duration,
}

/// Finds the addresses of a server, and connects to the first one that answers.
///
/// # Errors
///
/// Returns a problem if no address answers before the deadline.
pub async fn open(endpoint: &Endpoint, deadline: Deadline) -> Result<Opened, Problem> {
    let Endpoint { host, port } = endpoint;
    let start = Instant::now();
    let is_address = host.parse::<IpAddr>().is_ok();
    let lookup = tokio::net::lookup_host((host.as_str(), *port));
    let addresses = deadline
        .wait(&format!("find the address of {host}"), lookup)
        .await?;
    let addresses: Vec<_> = addresses.map(Iterator::collect).unwrap_or_default();
    if addresses.is_empty() {
        return Err(Problem::new(format!("macOS found no address for {host}."))
            .hint("Check the name, and the network connection of your Mac."));
    }
    let lookup = (!is_address).then(|| start.elapsed());
    let start = Instant::now();
    let stream = deadline
        .wait(&format!("connect to {endpoint}"), first_answer(addresses))
        .await?
        .map_err(|error| refused(endpoint, &error))?;
    let address = stream
        .peer_addr()
        .map_err(|error| refused(endpoint, &error))?;
    // A small request must not wait for more data.
    let _ = stream.set_nodelay(true);
    Ok(Opened {
        stream,
        address,
        lookup,
        connect: start.elapsed(),
    })
}

/// Connects to the addresses one after the other, and returns the first connection.
async fn first_answer(addresses: Vec<SocketAddr>) -> io::Result<TcpStream> {
    let mut attempts = JoinSet::new();
    let mut last_error = io::Error::from(ErrorKind::NotConnected);
    let mut waiting = addresses.into_iter().peekable();
    loop {
        if let Some(address) = waiting.next() {
            attempts.spawn(TcpStream::connect(address));
        }
        let has_next = waiting.peek().is_some();
        tokio::select! {
            result = attempts.join_next() => match result {
                Some(Ok(Ok(stream))) => return Ok(stream),
                Some(Ok(Err(error))) => last_error = error,
                Some(Err(error)) => last_error = error.into(),
                None if !has_next => return Err(last_error),
                None => {}
            },
            () = tokio::time::sleep(NEXT_ADDRESS_DELAY), if has_next => {}
        }
    }
}

fn refused(endpoint: &Endpoint, error: &io::Error) -> Problem {
    match error.kind() {
        ErrorKind::ConnectionRefused => Problem::new(format!("{endpoint} refused the connection."))
            .hint("Check the port, and whether the server runs."),
        ErrorKind::HostUnreachable | ErrorKind::NetworkUnreachable => {
            Problem::new(format!("Your Mac has no route to {endpoint}."))
                .hint("Check the network, and the permission Local Network in System Settings.")
        }
        _ => Problem::new(format!("Kogu could not connect to {endpoint}. {error}.")),
    }
}

/// Starts TLS on an open connection.
///
/// # Errors
///
/// Returns a problem if the server has no TLS, or if the verifier rejects its certificate.
pub async fn secure(
    stream: TcpStream,
    endpoint: &Endpoint,
    name: &str,
    verifier: Verifier,
    protocols: &[&str],
    deadline: Deadline,
) -> Result<(TlsStream<TcpStream>, Duration), Problem> {
    let start = Instant::now();
    let server = ServerName::try_from(name.to_owned())
        .map_err(|_| Problem::new(format!("TLS does not permit the server name {name}.")))?;
    let connector = TlsConnector::from(trust::settings(verifier, protocols)?);
    let stream = deadline
        .wait(
            &format!("start TLS with {endpoint}"),
            connector.connect(server, stream),
        )
        .await?
        .map_err(|error| insecure(endpoint, name, &error))?;
    Ok((stream, start.elapsed()))
}

/// Describes why TLS did not start.
fn insecure(endpoint: &Endpoint, name: &str, error: &io::Error) -> Problem {
    let inner = error.get_ref().and_then(|error| error.downcast_ref());
    match inner {
        Some(TlsError::InvalidCertificate(reason)) => {
            Problem::new(format!("{} Kogu sent no data.", distrust(name, reason)))
                .hint("Look at the certificate with the tool TLS Certificate.")
        }
        Some(TlsError::InvalidMessage(_)) => {
            Problem::new(format!("{endpoint} did not answer with TLS."))
                .hint("Check the port, or use a URL without TLS.")
        }
        Some(TlsError::AlertReceived(alert)) => Problem::new(format!(
            "{endpoint} refused the TLS connection with the alert {alert:?}."
        ))
        .hint("Check the host name. The server can also require a client certificate."),
        Some(TlsError::PeerIncompatible(_)) => {
            Problem::new(format!("{endpoint} supports neither TLS 1.2 nor TLS 1.3."))
        }
        Some(error) => Problem::new(format!("TLS with {endpoint} failed. {error}.")),
        None => Problem::new(format!("{endpoint} closed the connection during TLS."))
            .hint("Check whether the port expects TLS."),
    }
}

/// Describes why macOS rejects a certificate, as a complete sentence.
pub fn distrust(name: &str, reason: &CertificateError) -> String {
    match reason {
        CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. } => {
            format!("The certificate is not valid for the name {name}.")
        }
        CertificateError::Expired | CertificateError::ExpiredContext { .. } => {
            "The certificate expired.".to_owned()
        }
        CertificateError::Revoked => "The authority revoked the certificate.".to_owned(),
        CertificateError::UnknownIssuer => {
            "macOS does not trust the authority of the certificate.".to_owned()
        }
        CertificateError::BadEncoding => "The certificate is damaged.".to_owned(),
        CertificateError::Other(other) => {
            // The verifier adds the number of the error to the text of macOS.
            let text = other.to_string();
            let text = text
                .rsplit_once(": ")
                .map_or(text.as_str(), |(text, _)| text);
            format!("macOS does not trust the certificate: {text}.")
        }
        _ => "macOS does not trust the certificate.".to_owned(),
    }
}

/// Returns the usual name of a version of TLS.
pub fn version_name(version: ProtocolVersion) -> String {
    match version {
        ProtocolVersion::TLSv1_2 => "TLS 1.2".to_owned(),
        ProtocolVersion::TLSv1_3 => "TLS 1.3".to_owned(),
        other => format!("{other:?}"),
    }
}
