//! The server that receives the requests.

use std::{
    convert::Infallible,
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use http_body_util::{BodyExt as _, Full};
use hyper::{
    Request, Response, StatusCode,
    body::{Bytes, Incoming},
    header::{CONTENT_TYPE, HeaderValue},
    server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::{TokioIo, TokioTimer};
use kogu_tool::{Direction, Event, EventSink, Fact, Language, Report, Text, Tone, format};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::{Notify, oneshot},
    task::JoinSet,
    time::timeout,
};

use super::{BODY_LIMIT, EVENT_LIMIT, TOTAL_LIMIT};
use crate::{connect::HEADERS_LIMIT, content, shell};

/// The number of connections at the same time. More connections wait.
const CONNECTION_LIMIT: usize = 64;
/// The longest time for the headers and for the body. A silent program must not keep a
/// connection.
const READ_TIMEOUT: Duration = Duration::from_secs(30);
/// The longest time for the last answers after the last event.
const END_TIMEOUT: Duration = Duration::from_secs(2);
/// The time before the next attempt after macOS refused a connection.
const RETRY_DELAY: Duration = Duration::from_millis(100);
/// The headers that cURL writes itself.
const CURL_HEADERS: &[&str] = &[
    "connection",
    "content-length",
    "expect",
    "host",
    "transfer-encoding",
];

/// The answer to each request.
#[derive(Clone, Debug)]
pub struct Answer {
    /// The status.
    pub status: StatusCode,
    /// The value of the header `Content-Type`.
    pub media_type: Option<HeaderValue>,
    /// The body.
    pub body: Bytes,
}

/// The values that all connections share.
struct Shared {
    answer: Answer,
    port: u16,
    events: EventSink,
    requests: AtomicUsize,
    bytes: AtomicUsize,
    is_full: Notify,
}

/// Receives requests until the user stops the server or until the limit. Returns the last
/// event.
pub async fn serve(
    listener: TcpListener,
    answer: Answer,
    port: u16,
    mut stopped: oneshot::Receiver<()>,
    events: &EventSink,
) -> Event {
    let shared = Arc::new(Shared {
        answer,
        port,
        events: events.clone(),
        requests: AtomicUsize::new(0),
        bytes: AtomicUsize::new(0),
        is_full: Notify::new(),
    });
    // The end of the set closes all connections.
    let mut connections = JoinSet::new();
    loop {
        tokio::select! {
            _ = &mut stopped => {
                return Event::new(Direction::State, "Stopped");
            }
            () = shared.is_full.notified() => break,
            Some(_) = connections.join_next() => {}
            result = listener.accept(), if connections.len() < CONNECTION_LIMIT => match result {
                Ok((stream, peer)) => {
                    connections.spawn(connection(stream, peer, shared.clone()));
                }
                // For example, the app has too many open files.
                Err(_) => tokio::time::sleep(RETRY_DELAY).await,
            },
        }
    }
    drop(listener);
    let finish = async { while connections.join_next().await.is_some() {} };
    let _ = timeout(END_TIMEOUT, finish).await;
    let text = format!(
        "The server stops after {} or {} of data, because the window keeps all of them. Start the server again for more.",
        format::count(EVENT_LIMIT, "request"),
        format::bytes(TOTAL_LIMIT as u64)
    );
    // A request after the limit also counts, but it has no event.
    let amount = shared.requests.load(Ordering::Relaxed).min(EVENT_LIMIT);
    Event::new(Direction::State, "Stopped")
        .detail(format::count(amount, "request"))
        .content(Report::new().note(Tone::Caution, text))
}

async fn connection(stream: TcpStream, peer: SocketAddr, shared: Arc<Shared>) {
    let service = service_fn(|request| {
        let shared = shared.clone();
        async move { Ok::<_, Infallible>(receive(request, peer, &shared).await) }
    });
    // A broken connection has no request, so the list needs no event.
    let _ = http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(READ_TIMEOUT)
        .max_headers(HEADERS_LIMIT)
        .serve_connection(TokioIo::new(stream), service)
        .await;
}

/// Why a body is not complete.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fault {
    TooLong,
    Broken,
}

/// Reads one request, reports it, and answers it.
async fn receive(
    request: Request<Incoming>,
    peer: SocketAddr,
    shared: &Shared,
) -> Response<Full<Bytes>> {
    let number = shared.requests.fetch_add(1, Ordering::Relaxed);
    if number >= EVENT_LIMIT {
        return empty(StatusCode::SERVICE_UNAVAILABLE);
    }
    let (head, body) = request.into_parts();
    let mut content = Vec::new();
    let fault = timeout(READ_TIMEOUT, read(body, &mut content))
        .await
        .unwrap_or(Some(Fault::Broken));
    let request = Received {
        method: head.method.to_string(),
        path: head.uri.path().to_owned(),
        query: head.uri.query().map(str::to_owned),
        headers: head
            .headers
            .iter()
            .map(|(name, value)| {
                let value = String::from_utf8_lossy(value.as_bytes());
                (name.to_string(), value.into_owned())
            })
            .collect(),
        content,
        fault,
    };
    let size = request.content.len();
    shared.events.send(request.event(peer, shared.port));
    let total = shared.bytes.fetch_add(size, Ordering::Relaxed) + size;
    if number + 1 == EVENT_LIMIT || total >= TOTAL_LIMIT {
        shared.is_full.notify_one();
    }
    match fault {
        Some(Fault::TooLong) => empty(StatusCode::PAYLOAD_TOO_LARGE),
        _ => shared.answer.response(),
    }
}

/// Reads the body up to the limit.
async fn read(mut body: Incoming, content: &mut Vec<u8>) -> Option<Fault> {
    while let Some(frame) = body.frame().await {
        let Ok(frame) = frame else {
            return Some(Fault::Broken);
        };
        let Ok(data) = frame.into_data() else {
            continue;
        };
        content.extend_from_slice(&data);
        if content.len() > BODY_LIMIT {
            content.truncate(BODY_LIMIT);
            return Some(Fault::TooLong);
        }
    }
    None
}

fn empty(status: StatusCode) -> Response<Full<Bytes>> {
    let mut response = Response::new(Full::default());
    *response.status_mut() = status;
    response
}

impl Answer {
    fn response(&self) -> Response<Full<Bytes>> {
        let mut response = empty(self.status);
        // HTTP permits no body for both codes.
        if !matches!(
            self.status,
            StatusCode::NO_CONTENT | StatusCode::NOT_MODIFIED
        ) {
            *response.body_mut() = Full::new(self.body.clone());
        }
        if let Some(media_type) = &self.media_type
            && !self.body.is_empty()
        {
            response
                .headers_mut()
                .insert(CONTENT_TYPE, media_type.clone());
        }
        response
    }
}

/// A received request.
struct Received {
    method: String,
    path: String,
    query: Option<String>,
    headers: Vec<(String, String)>,
    content: Vec<u8>,
    fault: Option<Fault>,
}

impl Received {
    /// Returns the path with the query.
    fn target(&self) -> String {
        match &self.query {
            Some(query) => format!("{}?{query}", self.path),
            None => self.path.clone(),
        }
    }

    fn header(&self, name: &str) -> &str {
        let found = self.headers.iter().find(|(found, _)| found == name);
        found.map_or("", |(_, value)| value)
    }

    fn event(&self, peer: SocketAddr, port: u16) -> Event {
        let size = format::bytes(self.content.len() as u64);
        let mut report = Report::new();
        match self.fault {
            Some(Fault::TooLong) => {
                let text =
                    format!("The body is longer than {size}. The event contains only its start.");
                report = report.note(Tone::Bad, text);
            }
            Some(Fault::Broken) => {
                let text = "The connection ended before the end of the body.";
                report = report.note(Tone::Bad, text);
            }
            None => {}
        }
        report = report.facts(
            "Request",
            vec![
                Fact::new("Method", &self.method),
                Fact::new("Path", &self.path),
                Fact::new("Sender", peer.to_string()),
                Fact::new("Size", &size),
            ],
        );
        let decode = |text: &[u8]| {
            let pairs = url::form_urlencoded::parse(text);
            let pairs = pairs.map(|(name, value)| (name.into_owned(), value.into_owned()));
            pairs.collect::<Vec<_>>()
        };
        if let Some(query) = &self.query {
            let pairs = decode(query.as_bytes());
            report.push(content::pairs("Query", pairs.into_iter()));
        }
        report.push(content::pairs("Headers", self.headers.iter().cloned()));
        let media_type = self.header("content-type");
        if self.content.is_empty() {
            report = report.note(Tone::Plain, "The request has no body.");
        } else {
            if media_type.starts_with("application/x-www-form-urlencoded") {
                let pairs = decode(&self.content);
                report.push(content::pairs("Form", pairs.into_iter()));
            }
            content::push(&mut report, "Body", "request", &self.content, media_type);
        }
        if let Some(command) = self.command(port) {
            report.push(Text::new("cURL", command, Language::Shell, "request"));
        } else if self.fault.is_none() {
            let text = "The body is binary data, so the event has no cURL command.";
            report = report.note(Tone::Plain, text);
        }
        Event::new(
            Direction::Received,
            format!("{} {}", self.method, self.target()),
        )
        .detail(format!("{size} from {}", peer.ip()))
        .content(report)
    }

    /// Returns a command that sends the request again. A shell cannot contain binary data.
    fn command(&self, port: u16) -> Option<String> {
        if self.fault.is_some() || self.content.contains(&0) {
            return None;
        }
        let body = std::str::from_utf8(&self.content).ok()?;
        let url = format!("http://127.0.0.1:{port}{}", self.target());
        let mut words = Vec::new();
        if shell::has_pattern(&url) {
            words.push("--globoff".to_owned());
        }
        // `--request HEAD` waits for a body that never arrives. cURL permits no body with
        // `--head`.
        if self.method == "HEAD" && body.is_empty() {
            words.push("--head".to_owned());
        } else {
            words.push(format!("--request {}", shell::quote(&self.method)));
        }
        words.push(shell::quote(&url));
        for (name, value) in &self.headers {
            if CURL_HEADERS.contains(&name.as_str()) {
                continue;
            }
            // cURL sends a header without a value only with a semicolon.
            let line = if value.is_empty() {
                format!("{name};")
            } else {
                format!("{name}: {value}")
            };
            words.push(format!("--header {}", shell::quote(&line)));
        }
        if !body.is_empty() {
            words.push(format!("--data-raw {}", shell::quote(body)));
        }
        Some(format!("curl {}\n", words.join(" \\\n  ")))
    }
}
