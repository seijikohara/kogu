//! The tool that receives HTTP requests.

mod serve;
#[cfg(test)]
mod tests;

use std::{
    io::ErrorKind,
    net::{IpAddr, Ipv4Addr, UdpSocket},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use hyper::{StatusCode, body::Bytes, header::CONTENT_TYPE};
use kogu_tool::{
    Choice, Control, Direction, Event, EventSink, Fact, Field, Group, Info, Input, Language,
    Problem, Report, Session, Tone, Tool, Trigger,
};
use tokio::{net::TcpListener, sync::oneshot};

use crate::{http::request::header, runtime};
use serve::Answer;

static INFO: Info = Info {
    id: "webhook",
    name: "Webhook Receiver",
    summary: "Receive HTTP requests on your Mac, and look at them",
    group: Group::Network,
    keywords: &[
        "http",
        "server",
        "callback",
        "request bin",
        "listen",
        "localhost",
    ],
    icon: "webhook",
    contacts: Some(
        "Kogu contacts no server. Other programs contact Kogu from a click on Start until a click on Stop.",
    ),
};

const ADDRESSES: &[Choice] = &[
    Choice::new("local", "This Mac only"),
    Choice::new("all", "All network interfaces"),
];
const MEDIA_TYPES: &[&str] = &[
    "text/plain",
    "application/json",
    "application/xml",
    "text/html",
];
/// The longest body of a request, in bytes. The window keeps all requests.
const BODY_LIMIT: usize = 10_000_000;
/// The number of requests before the server stops.
const EVENT_LIMIT: usize = 1000;
/// The size of all bodies before the server stops, in bytes.
const TOTAL_LIMIT: usize = 200_000_000;

/// Receives HTTP requests.
#[derive(Debug)]
pub struct Webhook;

impl Tool for Webhook {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn fields(&self, _: &Input) -> Vec<Field> {
        vec![
            Field::number("port", "Port", 0, 0, 65_535).help("0 selects a free port."),
            Field::choice("address", "Reachable from", ADDRESSES).help(
                "With all network interfaces, each device in your network can send requests to the server.",
            ),
            // HTTP permits a final answer only from 200.
            Field::number("status", "Status of the answer", 200, 200, 599),
            Field::line("content_type", "Content type of the answer")
                .prefill("text/plain")
                .suggest(MEDIA_TYPES)
                .optional(),
            Field::text("body", "Body of the answer", Language::Plain).optional(),
        ]
    }

    fn trigger(&self, _: &Input) -> Trigger {
        Trigger::Session {
            start: "Start",
            stop: "Stop",
            can_send: false,
        }
    }

    fn run(&self, _: &Input, _: &Control) -> Result<Report, Problem> {
        Err(Problem::new("The tool has no result without a request."))
    }

    fn start(
        &self,
        input: &Input,
        events: EventSink,
        control: &Control,
    ) -> Result<Box<dyn Session>, Problem> {
        let answer = read_answer(input)?;
        // The field limits the number to the range of a port.
        let port = u16::try_from(input.number("port")).unwrap_or(0);
        let is_local = input.choice("address") != "all";
        let ip = if is_local {
            Ipv4Addr::LOCALHOST
        } else {
            Ipv4Addr::UNSPECIFIED
        };
        let listener = runtime::run(control, async {
            TcpListener::bind((ip, port))
                .await
                .map_err(|error| unavailable(port, &error))
        })?;
        let port = listener
            .local_addr()
            .map_err(|error| unavailable(port, &error))?
            .port();
        let reach = if is_local {
            Reach::ThisMac
        } else {
            Reach::Network(network_address())
        };
        events.send(started(port, reach));

        let (stop, stopped) = oneshot::channel();
        let is_active = Arc::new(AtomicBool::new(true));
        let state = is_active.clone();
        runtime::runtime()?.spawn(async move {
            let end = serve::serve(listener, answer, port, stopped, &events).await;
            state.store(false, Ordering::Release);
            events.send(end);
        });
        Ok(Box::new(Server {
            _stop: stop,
            is_active,
        }))
    }

    fn receive(&self, text: &Arc<str>) -> Option<Input> {
        // A text from another tool is the body of the answer.
        Some(Input::new("").with("body", text))
    }
}

/// An active server. Its end stops the server.
#[derive(Debug)]
struct Server {
    _stop: oneshot::Sender<()>,
    is_active: Arc<AtomicBool>,
}

impl Session for Server {
    fn is_active(&self) -> bool {
        self.is_active.load(Ordering::Acquire)
    }
}

/// Who can send requests to the server.
#[derive(Clone, Copy, Debug)]
enum Reach {
    /// The programs of the same Mac.
    ThisMac,
    /// All devices of the network. The value is the address of the Mac.
    Network(Option<IpAddr>),
}

fn started(port: u16, reach: Reach) -> Event {
    let local = format!("http://127.0.0.1:{port}/");
    let (url, report) = match reach {
        Reach::ThisMac => (local.clone(), Report::new()),
        Reach::Network(address) => {
            let url = address.map_or_else(|| local.clone(), |ip| format!("http://{ip}:{port}/"));
            let text = "Each device in your network can send requests to the server. Stop the server when you do not need it.";
            (url, Report::new().note(Tone::Caution, text))
        }
    };
    let mut facts = vec![Fact::new("URL", &url)];
    if url != local {
        facts.push(Fact::new("URL on this Mac", local));
    }
    let detail = match reach {
        Reach::ThisMac => "Only for this Mac",
        Reach::Network(_) => "For all devices in the network",
    };
    Event::new(Direction::State, format!("Listening on {url}"))
        .detail(detail)
        .content(report.facts("Server", facts))
}

/// Returns the address of the Mac in its network. A UDP socket sends nothing when it gets
/// the address of another computer, but macOS selects the network interface.
fn network_address() -> Option<IpAddr> {
    /// An address for documentation (RFC 5737). No computer has it.
    const ANY_COMPUTER: (Ipv4Addr, u16) = (Ipv4Addr::new(192, 0, 2, 1), 9);
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect(ANY_COMPUTER).ok()?;
    let address = socket.local_addr().ok()?.ip();
    (!address.is_unspecified()).then_some(address)
}

fn read_answer(input: &Input) -> Result<Answer, Problem> {
    let status = u16::try_from(input.number("status"))
        .ok()
        .and_then(|code| StatusCode::from_u16(code).ok())
        .unwrap_or(StatusCode::OK);
    let media_type = input.text("content_type").trim();
    let media_type = if media_type.is_empty() {
        None
    } else {
        let (_, value) = header(CONTENT_TYPE.as_str(), media_type)
            .map_err(|problem| problem.in_field("content_type"))?;
        Some(value)
    };
    Ok(Answer {
        status,
        media_type,
        body: Bytes::copy_from_slice(input.text("body").as_bytes()),
    })
}

fn unavailable(port: u16, error: &std::io::Error) -> Problem {
    let problem = match error.kind() {
        ErrorKind::AddrInUse => Problem::new(format!("Another program uses the port {port}."))
            .hint("Type another port, or type 0 for a free port."),
        ErrorKind::PermissionDenied => {
            Problem::new(format!("macOS does not let Kogu use the port {port}."))
                .hint("Type a port from 1024 to 65535.")
        }
        _ => Problem::new(format!("Kogu cannot use the port {port}. {error}."))
            .hint("Type 0 for a free port."),
    };
    problem.in_field("port")
}
