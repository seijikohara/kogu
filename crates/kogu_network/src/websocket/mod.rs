//! The tool that connects to a WebSocket server.

mod exchange;
#[cfg(test)]
mod tests;

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use hyper::header::{AUTHORIZATION, HeaderMap, HeaderValue, SEC_WEBSOCKET_PROTOCOL};
use kogu_tool::{
    Clip, Confidence, Control, Direction, Event, EventSink, Fact, Field, Group, Info, Input,
    Problem, Recognition, Report, Session, Tool, Trigger,
};
use tokio::sync::{
    mpsc::{UnboundedSender, unbounded_channel},
    oneshot,
};
use tokio_tungstenite::{
    client_async_with_config,
    tungstenite::{
        Error as SocketError, client::IntoClientRequest as _, protocol::WebSocketConfig,
    },
};
use url::Url;

use crate::{
    address,
    connect::{self, Endpoint, Transport},
    content,
    http::request::{basic, header},
    runtime::{self, Deadline},
    trust,
};

static INFO: Info = Info {
    id: "websocket",
    name: "WebSocket",
    summary: "Connect to a WebSocket server, and exchange messages",
    group: Group::Network,
    keywords: &["ws", "wss", "socket", "realtime", "message"],
    icon: "arrow-left-right",
    contacts: Some(
        "Kogu contacts the server of the URL from a click on Connect until a click on Disconnect. macOS can contact the authority of the certificate.",
    ),
};

const SCHEMES: [&str; 2] = ["wss", "ws"];
/// The time limit for the connection.
const TIMEOUT: Duration = Duration::from_secs(30);
/// The longest message, in bytes. The app keeps each message in the memory.
const MESSAGE_LIMIT: usize = 10_000_000;
/// The longest URL that the start page recognizes, in bytes.
const URL_LIMIT: usize = 8192;
/// The headers that belong to the protocol. A second value would break the handshake.
const OWN_HEADERS: &[&str] = &[
    "connection",
    "sec-websocket-extensions",
    "sec-websocket-key",
    "sec-websocket-protocol",
    "sec-websocket-version",
    "upgrade",
];

/// Connects to a WebSocket server.
#[derive(Debug)]
pub struct WebSocket;

impl Tool for WebSocket {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn fields(&self, _: &Input) -> Vec<Field> {
        vec![
            Field::line("url", "URL").hint("wss://example.com/socket"),
            Field::pairs(
                "headers",
                "Headers",
                &["Authorization", "Cookie", "Origin", "User-Agent"],
                &[],
            ),
            Field::line("protocols", "Protocols")
                .hint("graphql-transport-ws")
                .help("Separate several protocols with commas. The server selects one.")
                .suggest(&[
                    "graphql-transport-ws",
                    "graphql-ws",
                    "mqtt",
                    "ocpp1.6",
                    "wamp.2.json",
                ])
                .optional(),
        ]
    }

    fn trigger(&self, _: &Input) -> Trigger {
        Trigger::Session {
            start: "Connect",
            stop: "Disconnect",
            can_send: true,
        }
    }

    fn run(&self, _: &Input, _: &Control) -> Result<Report, Problem> {
        Err(Problem::new("The tool has no result without a connection."))
    }

    fn start(
        &self,
        input: &Input,
        events: EventSink,
        control: &Control,
    ) -> Result<Box<dyn Session>, Problem> {
        let mut url = address::read(input.text("url"), SCHEMES)?;
        url.set_fragment(None);
        let mut headers = read_headers(input)?;
        if let Some((user, password)) = address::take_user(&mut url)
            && !headers.contains_key(AUTHORIZATION)
        {
            let (name, value) = header("authorization", &basic(&user, &password))?;
            headers.insert(name, value);
        }
        let (socket, connected) = runtime::run(control, connect(&url, headers))?;
        events.send(connected);

        let (outgoing, texts) = unbounded_channel();
        let (stop, stopped) = oneshot::channel();
        let is_active = Arc::new(AtomicBool::new(true));
        let state = is_active.clone();
        runtime::runtime()?.spawn(async move {
            let end = exchange::exchange(socket, texts, stopped, &events).await;
            // The window looks at the state after the last event.
            state.store(false, Ordering::Release);
            events.send(end);
        });
        Ok(Box::new(Connection {
            outgoing,
            _stop: stop,
            is_active,
        }))
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Text(text) = clip else {
            return None;
        };
        let is_url = text.len() <= URL_LIMIT
            && (text.starts_with("ws://") || text.starts_with("wss://"))
            && !text.contains(char::is_whitespace);
        if !is_url {
            return None;
        }
        let url = Url::parse(text).ok()?;
        let description = format!("WebSocket, {}", url.host_str()?);
        let input = Input::new("").with("url", text);
        Some(Recognition::new(Confidence::Certain, description, input))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        Some(Input::new(mode).with("url", "wss://live.example.com/orders"))
    }
}

/// An open connection. Its end closes the connection.
#[derive(Debug)]
struct Connection {
    outgoing: UnboundedSender<String>,
    /// The end of the value tells the task to stop, also while a message waits.
    _stop: oneshot::Sender<()>,
    is_active: Arc<AtomicBool>,
}

impl Session for Connection {
    fn is_active(&self) -> bool {
        self.is_active.load(Ordering::Acquire)
    }

    fn send(&mut self, text: &str) -> Result<(), Problem> {
        let closed = || Problem::new("The connection is closed.").hint("Connect again.");
        if !self.is_active() {
            return Err(closed());
        }
        self.outgoing.send(text.to_owned()).map_err(|_| closed())
    }
}

/// The WebSocket, and the bytes below it.
type Socket = tokio_tungstenite::WebSocketStream<Box<dyn Transport>>;

fn read_headers(input: &Input) -> Result<HeaderMap, Problem> {
    let mut headers = HeaderMap::new();
    for (name, value) in input.pairs("headers") {
        let in_field = |problem: Problem| problem.in_field("headers");
        if OWN_HEADERS.iter().any(|own| own.eq_ignore_ascii_case(name)) {
            let problem = Problem::new(format!("Kogu writes the header {name} itself."))
                .hint("Remove the row. The field Protocols contains the protocols.");
            return Err(in_field(problem));
        }
        let (name, value) = header(name, value.trim()).map_err(in_field)?;
        headers.append(name, value);
    }
    let protocols: Vec<_> = input
        .text("protocols")
        .split(',')
        .map(str::trim)
        .filter(|protocol| !protocol.is_empty())
        .collect();
    // RFC 6455 permits the characters of a token.
    let is_token = |c: char| c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c);
    if let Some(wrong) = protocols
        .iter()
        .find(|protocol| !protocol.chars().all(is_token))
    {
        return Err(
            Problem::new(format!("\"{wrong}\" is not a name of a protocol."))
                .hint("Separate the protocols with commas.")
                .in_field("protocols"),
        );
    }
    if let Ok(value) = HeaderValue::from_str(&protocols.join(", "))
        && !protocols.is_empty()
    {
        headers.insert(SEC_WEBSOCKET_PROTOCOL, value);
    }
    Ok(headers)
}

/// Opens the connection, and describes it.
async fn connect(url: &Url, headers: HeaderMap) -> Result<(Socket, Event), Problem> {
    let deadline = Deadline::new(TIMEOUT);
    let is_secure = url.scheme() == "wss";
    let endpoint = Endpoint::of(url, if is_secure { 443 } else { 80 })
        .ok_or_else(|| Problem::new("The URL has no host.").in_field("url"))?;
    let mut request = url.as_str().into_client_request().map_err(|_| {
        Problem::new("HTTP does not permit a character in the URL.").in_field("url")
    })?;
    for name in headers.keys() {
        request.headers_mut().remove(name);
    }
    request.headers_mut().extend(headers);

    let opened = connect::open(&endpoint, deadline).await?;
    let mut facts = vec![
        Fact::new("URL", url.as_str()),
        Fact::new("Server", opened.address.to_string()),
    ];
    let stream: Box<dyn Transport> = if is_secure {
        let (stream, _) = connect::secure(
            opened.stream,
            &endpoint,
            &endpoint.host,
            trust::system()?,
            &["http/1.1"],
            deadline,
        )
        .await?;
        let version = stream.get_ref().1.protocol_version();
        facts.extend(version.map(|version| Fact::new("TLS", connect::version_name(version))));
        Box::new(stream)
    } else {
        Box::new(opened.stream)
    };
    let settings = WebSocketConfig::default()
        .max_message_size(Some(MESSAGE_LIMIT))
        .max_frame_size(Some(MESSAGE_LIMIT));
    let (socket, response) = deadline
        .wait(
            &format!("open a WebSocket with {endpoint}"),
            client_async_with_config(request, stream, Some(settings)),
        )
        .await?
        .map_err(|error| rejected(&endpoint, &error))?;

    let headers = response.headers();
    if let Some(protocol) = headers.get(SEC_WEBSOCKET_PROTOCOL) {
        let protocol = String::from_utf8_lossy(protocol.as_bytes());
        facts.push(Fact::new("Protocol", protocol));
    }
    let headers = headers.iter().map(|(name, value)| {
        let value = String::from_utf8_lossy(value.as_bytes()).into_owned();
        (name.to_string(), value)
    });
    let report = Report::new()
        .facts("Connection", facts)
        .with(content::pairs("Headers of the answer", headers));
    let event = Event::new(Direction::State, "Connected")
        .detail(endpoint.to_string())
        .content(report);
    Ok((socket, event))
}

/// Describes why the server did not open a WebSocket.
fn rejected(endpoint: &Endpoint, error: &SocketError) -> Problem {
    let start = format!("{endpoint} did not open a WebSocket.");
    match error {
        SocketError::Http(response) => {
            let status = response.status();
            Problem::new(format!("{start} It answered with {status}."))
                .hint("Check the path of the URL, and the headers that the server needs.")
        }
        SocketError::Io(_) => {
            Problem::new(format!("{start} It closed the connection.")).hint("Check the port.")
        }
        error => Problem::new(format!("{start} {error}.")).hint("Check the URL and the protocols."),
    }
}
