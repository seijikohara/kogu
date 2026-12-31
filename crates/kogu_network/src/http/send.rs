//! The exchange with a server.

use std::{net::SocketAddr, time::Duration};

use http_body_util::{BodyExt as _, Full};
use hyper::{
    HeaderMap, Method, StatusCode, Uri, Version,
    body::{Bytes, Incoming},
    client::conn::{http1, http2},
    header::{CONTENT_LENGTH, HOST, HeaderValue, LOCATION},
};
use hyper_util::rt::{TokioExecutor, TokioIo};
use kogu_tool::{Control, Problem, Progress, format};
use tokio::{task::JoinSet, time::Instant};
use url::{Position, Url};

use super::request::{Body, Request};
use crate::{
    connect::{self, Endpoint, HEADERS_LIMIT, Transport},
    runtime::Deadline,
    trust::Verifier,
};

/// The longest answer, in bytes. The app keeps the answer in the memory.
pub const ANSWER_LIMIT: usize = 50_000_000;
/// The number of redirects that Kogu follows. Browsers stop after 20.
const REDIRECT_LIMIT: usize = 10;
/// The headers that belong to a connection of HTTP/1.1. HTTP/2 forbids them.
const CONNECTION_HEADERS: &[&str] = &[
    "connection",
    "keep-alive",
    "proxy-connection",
    "te",
    "transfer-encoding",
    "upgrade",
];

/// The time of each step. A step that did not happen has no time.
#[derive(Clone, Copy, Debug, Default)]
pub struct Times {
    /// The search for the address.
    pub lookup: Option<Duration>,
    /// The connection.
    pub connect: Duration,
    /// The start of TLS.
    pub tls: Option<Duration>,
    /// The time from the start of the request to the headers of the answer.
    pub first_byte: Duration,
    /// The complete request, with all redirects.
    pub total: Duration,
}

/// A redirect that Kogu followed.
#[derive(Clone, Debug)]
pub struct Redirect {
    /// The status of the answer.
    pub status: StatusCode,
    /// The address that sent the answer.
    pub from: Url,
    /// The next address.
    pub to: Url,
}

/// Why a body is not complete.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    /// The body is longer than the limit.
    TooLong,
    /// The connection ended.
    Broken,
}

/// The answer of a server.
#[derive(Debug)]
pub struct Answer {
    /// The address of the last request.
    pub url: Url,
    /// The address of the server.
    pub address: SocketAddr,
    /// The version of TLS, such as `TLSv1_3`.
    pub tls: Option<String>,
    /// The version of HTTP.
    pub version: Version,
    /// The status.
    pub status: StatusCode,
    /// The headers.
    pub headers: HeaderMap,
    /// The body as the server sent it.
    pub body: Vec<u8>,
    /// Why the body is not complete.
    pub cut: Option<Cut>,
    /// The redirects before the answer.
    pub redirects: Vec<Redirect>,
    /// Why Kogu did not follow the last redirect.
    pub stop: Option<String>,
    /// The time of each step.
    pub times: Times,
    /// The method and the headers of the last request. A secret value is `None`.
    pub sent: (String, Vec<(String, Option<String>)>),
}

/// Sends a request, and follows the redirects.
///
/// # Errors
///
/// Returns a problem if the server does not answer.
pub async fn send(
    mut request: Request,
    verifier: Verifier,
    control: &Control,
) -> Result<Answer, Problem> {
    let deadline = Deadline::new(request.timeout);
    let start = Instant::now();
    let mut body = Bytes::from(request.body.bytes()?);
    let mut redirects = Vec::new();
    loop {
        let mut answer = exchange(&request, body.clone(), &verifier, deadline, control).await?;
        let next = if request.follows_redirects {
            next_url(&answer, redirects.len())
        } else {
            Ok(None)
        };
        match next {
            Ok(Some(to)) => {
                let status = answer.status;
                let from = answer.url;
                if status == StatusCode::SEE_OTHER && request.method != "HEAD"
                    || matches!(status.as_u16(), 301 | 302) && request.method == "POST"
                {
                    // Browsers and cURL also change the method.
                    request.method = "GET";
                    request.body = Body::None;
                    request
                        .headers
                        .retain(|(name, _)| !name.to_ascii_lowercase().starts_with("content-"));
                    body = Bytes::new();
                }
                if to.origin() != from.origin() {
                    request.change_server();
                }
                request.url = to.clone();
                redirects.push(Redirect { status, from, to });
            }
            Ok(None) => {
                answer.redirects = redirects;
                answer.times.total = start.elapsed();
                return Ok(answer);
            }
            Err(reason) => {
                answer.stop = Some(reason);
                answer.redirects = redirects;
                answer.times.total = start.elapsed();
                return Ok(answer);
            }
        }
    }
}

/// Returns the address of a redirect, or the reason why Kogu does not follow it.
fn next_url(answer: &Answer, followed: usize) -> Result<Option<Url>, String> {
    if !matches!(answer.status.as_u16(), 301 | 302 | 303 | 307 | 308) {
        return Ok(None);
    }
    let Some(location) = answer.headers.get(LOCATION) else {
        return Ok(None);
    };
    if followed == REDIRECT_LIMIT {
        return Err(format!("Kogu stopped after {REDIRECT_LIMIT} redirects."));
    }
    let location = String::from_utf8_lossy(location.as_bytes());
    let mut url = answer
        .url
        .join(&location)
        .map_err(|_| format!("Kogu cannot read the address of the redirect: {location}."))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(format!(
            "Kogu does not follow a redirect to {}://.",
            url.scheme()
        ));
    }
    url.set_fragment(None);
    Ok(Some(url))
}

/// Sends one request on a new connection.
async fn exchange(
    request: &Request,
    body: Bytes,
    verifier: &Verifier,
    deadline: Deadline,
    control: &Control,
) -> Result<Answer, Problem> {
    let url = &request.url;
    let is_secure = url.scheme() == "https";
    let endpoint = Endpoint::of(url, if is_secure { 443 } else { 80 })
        .ok_or_else(|| Problem::new("The URL has no host.").in_field("url"))?;
    let opened = connect::open(&endpoint, deadline).await?;
    let mut times = Times {
        lookup: opened.lookup,
        connect: opened.connect,
        ..Times::default()
    };
    let mut tls = None;
    let mut is_http2 = false;
    let stream: Box<dyn Transport> = if is_secure {
        let protocols = ["h2", "http/1.1"];
        let verifier = verifier.clone();
        let (stream, time) = connect::secure(
            opened.stream,
            &endpoint,
            &endpoint.host,
            verifier,
            &protocols,
            deadline,
        )
        .await?;
        times.tls = Some(time);
        let connection = stream.get_ref().1;
        tls = connection.protocol_version().map(connect::version_name);
        is_http2 = connection.alpn_protocol() == Some(b"h2");
        Box::new(stream)
    } else {
        Box::new(opened.stream)
    };

    let start = Instant::now();
    let message = message(request, body, is_http2)?;
    let sent = sent(request, &message);
    // The end of the set closes the connection.
    let mut tasks = JoinSet::new();
    let answer = async {
        let stream = TokioIo::new(stream);
        if is_http2 {
            let (mut sender, connection) = http2::handshake(TokioExecutor::new(), stream).await?;
            tasks.spawn(async move { connection.await.is_ok() });
            sender.send_request(message).await
        } else {
            let (mut sender, connection) = http1::Builder::new()
                .max_headers(HEADERS_LIMIT)
                .handshake(stream)
                .await?;
            tasks.spawn(async move { connection.await.is_ok() });
            sender.send_request(message).await
        }
    };
    let answer = deadline
        .wait(&format!("get an answer from {endpoint}"), answer)
        .await?
        .map_err(|error| broken(&endpoint, &error))?;
    times.first_byte = start.elapsed();

    let (head, incoming) = answer.into_parts();
    let (body, cut) = deadline
        .wait(
            &format!("receive the complete answer of {endpoint}"),
            receive(incoming, &head.headers, control),
        )
        .await?;
    Ok(Answer {
        url: url.clone(),
        address: opened.address,
        tls,
        version: head.version,
        status: head.status,
        headers: head.headers,
        body,
        cut,
        redirects: Vec::new(),
        stop: None,
        times,
        sent,
    })
}

/// Creates the message for the connection.
fn message(
    request: &Request,
    body: Bytes,
    is_http2: bool,
) -> Result<hyper::Request<Full<Bytes>>, Problem> {
    let wrong_url = || Problem::new("HTTP does not permit a character in the URL.").in_field("url");
    let url = &request.url;
    let method = Method::from_bytes(request.method.as_bytes())
        .map_err(|_| Problem::new("HTTP does not permit the method."))?;
    let has_body = request.body != Body::None;
    let mut headers = HeaderMap::new();
    for (name, value) in request.all_headers()? {
        headers.append(name, value);
    }
    let host = match headers.remove(HOST) {
        Some(host) => host,
        None => HeaderValue::from_str(&url[Position::BeforeHost..Position::AfterPort])
            .map_err(|_| wrong_url())?,
    };
    let target = &url[Position::BeforePath..Position::AfterQuery];
    let uri = if is_http2 {
        for name in CONNECTION_HEADERS {
            headers.remove(*name);
        }
        let host = host.to_str().map_err(|_| wrong_url())?;
        Uri::builder()
            .scheme(url.scheme())
            .authority(host)
            .path_and_query(target)
            .build()
    } else {
        headers.insert(HOST, host);
        Uri::builder().path_and_query(target).build()
    };
    // The bytes give the correct length. An own value could cut the body.
    headers.remove(CONTENT_LENGTH);
    if has_body {
        headers.insert(CONTENT_LENGTH, body.len().into());
    }
    let mut message = hyper::Request::new(Full::new(body));
    *message.method_mut() = method;
    *message.uri_mut() = uri.map_err(|_| wrong_url())?;
    *message.headers_mut() = headers;
    Ok(message)
}

fn sent(
    request: &Request,
    message: &hyper::Request<Full<Bytes>>,
) -> (String, Vec<(String, Option<String>)>) {
    let headers = message.headers().iter().map(|(name, value)| {
        let value = (!request.is_secret(name.as_str()))
            .then(|| String::from_utf8_lossy(value.as_bytes()).into_owned());
        (name.to_string(), value)
    });
    (request.method.to_owned(), headers.collect())
}

/// Reads the body until its end, until the limit, or until an error. The start of a body can
/// explain the error.
async fn receive(
    mut body: Incoming,
    headers: &HeaderMap,
    control: &Control,
) -> (Vec<u8>, Option<Cut>) {
    let total = headers
        .get(CONTENT_LENGTH)
        .and_then(|length| length.to_str().ok()?.parse().ok());
    let mut content = Vec::new();
    while let Some(frame) = body.frame().await {
        let Ok(frame) = frame else {
            return (content, Some(Cut::Broken));
        };
        let Ok(data) = frame.into_data() else {
            continue;
        };
        content.extend_from_slice(&data);
        control.report(Progress {
            done: content.len() as u64,
            total,
            text: format::bytes(content.len() as u64),
        });
        if content.len() > ANSWER_LIMIT {
            content.truncate(ANSWER_LIMIT);
            return (content, Some(Cut::TooLong));
        }
    }
    (content, None)
}

fn broken(endpoint: &Endpoint, error: &hyper::Error) -> Problem {
    if error.is_parse_too_large() {
        // `hyper` stops at 417,792 bytes, and does not tell which limit applies.
        return Problem::new(format!("The answer of {endpoint} has too many headers.")).hint(
            format!("Kogu reads up to {HEADERS_LIMIT} headers with a total of about 400 KB."),
        );
    }
    if error.is_parse() {
        return Problem::new(format!("{endpoint} did not answer with HTTP."))
            .hint("Check the port, and whether the server needs http:// or https://.");
    }
    if error.is_closed() || error.is_incomplete_message() || error.is_canceled() {
        return Problem::new(format!(
            "{endpoint} closed the connection before the end of the answer."
        ))
        .hint("Check the port, and whether the server needs http:// or https://.");
    }
    Problem::new(format!("The exchange with {endpoint} failed: {error}."))
}
