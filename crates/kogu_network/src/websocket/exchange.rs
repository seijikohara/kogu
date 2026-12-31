//! The messages of an open connection.

use std::time::Duration;

use futures_util::{SinkExt as _, StreamExt as _};
use kogu_tool::{Direction, Event, EventSink, Report, Tone, format};
use tokio::{
    sync::{mpsc::UnboundedReceiver, oneshot},
    time::{Instant, MissedTickBehavior, interval_at, timeout},
};
use tokio_tungstenite::tungstenite::{
    Error as SocketError, Message,
    error::{CapacityError, ProtocolError},
    protocol::{CloseFrame, frame::coding::CloseCode},
};

use super::{MESSAGE_LIMIT, Socket};
use crate::content;

/// The number of messages of one connection. The window keeps all of them.
const EVENT_LIMIT: usize = 10_000;
/// The size of all received messages of one connection, in bytes.
const TOTAL_LIMIT: usize = 200_000_000;
/// The time between two events about pings. Some servers send a ping each second.
const PING_INTERVAL: Duration = Duration::from_secs(60);
/// The longest time for the last message of the server.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);
/// The length of the start of a message in the list, in characters.
const TITLE_LENGTH: usize = 120;

/// Why the connection ended.
enum End {
    /// The user stopped the tool.
    User,
    /// The server sent a close message.
    Server(Option<CloseFrame>),
    /// The connection reached a limit of the tool.
    Limit,
    /// The connection failed.
    Failed(SocketError),
}

/// The amount of received data, and the unreported pings.
#[derive(Default)]
struct Totals {
    messages: usize,
    bytes: usize,
    pings: usize,
}

/// Exchanges messages until the end of the connection, and returns the last event.
pub async fn exchange(
    mut socket: Socket,
    mut texts: UnboundedReceiver<String>,
    mut stopped: oneshot::Receiver<()>,
    events: &EventSink,
) -> Event {
    let mut totals = Totals::default();
    let mut timer = interval_at(Instant::now() + PING_INTERVAL, PING_INTERVAL);
    timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let end = loop {
        tokio::select! {
            _ = &mut stopped => break End::User,
            Some(text) = texts.recv() => {
                let message = Message::text(text.as_str());
                // A server that reads nothing must not stop the button of the user.
                let result = tokio::select! {
                    _ = &mut stopped => break End::User,
                    result = socket.send(message) => result,
                };
                if let Err(error) = result {
                    break End::Failed(error);
                }
                totals.messages += 1;
                events.send(text_event(Direction::Sent, &text));
            }
            message = socket.next() => match message {
                Some(Ok(message)) => {
                    totals.bytes = totals.bytes.saturating_add(message.len());
                    match message {
                        Message::Text(text) => {
                            totals.messages += 1;
                            events.send(text_event(Direction::Received, &text));
                        }
                        Message::Binary(bytes) => {
                            totals.messages += 1;
                            events.send(binary_event(&bytes));
                        }
                        // The library answers a ping.
                        Message::Ping(_) => totals.pings += 1,
                        Message::Close(frame) => break End::Server(frame),
                        Message::Pong(_) | Message::Frame(_) => {}
                    }
                }
                Some(Err(error)) => break End::Failed(error),
                None => break End::Server(None),
            },
            _ = timer.tick() => totals.report_pings(events),
        }
        if totals.messages >= EVENT_LIMIT || totals.bytes >= TOTAL_LIMIT {
            break End::Limit;
        }
    };
    totals.report_pings(events);
    if !matches!(end, End::Failed(_)) {
        let _ = timeout(CLOSE_TIMEOUT, close(&mut socket)).await;
    }
    last_event(end)
}

/// Sends the close message, and waits for the end of the connection.
async fn close(socket: &mut Socket) {
    let frame = CloseFrame {
        code: CloseCode::Normal,
        reason: "".into(),
    };
    // An error shows that the connection is already closed.
    if socket.close(Some(frame)).await.is_ok() {
        while let Some(Ok(_)) = socket.next().await {}
    }
}

impl Totals {
    fn report_pings(&mut self, events: &EventSink) {
        if self.pings > 0 {
            let title = format!("Answered {}", format::count(self.pings, "ping"));
            events.send(Event::new(Direction::State, title));
            self.pings = 0;
        }
    }
}

fn text_event(direction: Direction, text: &str) -> Event {
    let mut report = Report::new();
    if text.is_empty() {
        report = report.note(Tone::Plain, "The message is empty.");
    } else {
        content::push(&mut report, "Message", "message", text.as_bytes(), "");
    }
    let title = title(text);
    let title = if title.is_empty() {
        "Empty message".to_owned()
    } else {
        title
    };
    Event::new(direction, title)
        .detail(format::bytes(text.len() as u64))
        .content(report)
}

/// Returns the start of a text in one line.
fn title(text: &str) -> String {
    let mut title = String::new();
    // A long message needs only its start.
    let start = &text[..text.floor_char_boundary(TITLE_LENGTH * 8)];
    for word in start.split_whitespace() {
        if !title.is_empty() {
            title.push(' ');
        }
        title.push_str(word);
    }
    let is_short = title.chars().count() <= TITLE_LENGTH;
    if is_short && start.len() == text.len() {
        return title;
    }
    let mut title: String = title.chars().take(TITLE_LENGTH).collect();
    title.push('…');
    title
}

fn binary_event(bytes: &[u8]) -> Event {
    let mut report = Report::new();
    // Some servers send JSON as binary data.
    content::push(&mut report, "Message", "message", bytes, "");
    Event::new(Direction::Received, "Binary message")
        .detail(format::bytes(bytes.len() as u64))
        .content(report)
}

fn last_event(end: End) -> Event {
    let disconnected = |detail: String, tone, text: String| {
        Event::new(Direction::State, "Disconnected")
            .detail(detail)
            .content(Report::new().note(tone, text))
    };
    match end {
        End::User => disconnected(
            "Kogu closed the connection".to_owned(),
            Tone::Plain,
            "Kogu closed the connection with the code 1000 (Normal closure).".to_owned(),
        ),
        End::Limit => disconnected(
            "Kogu closed the connection at its limit".to_owned(),
            Tone::Caution,
            format!(
                "Kogu closes a connection after {} or {} of received data.",
                format::count(EVENT_LIMIT, "message"),
                format::bytes(TOTAL_LIMIT as u64)
            ),
        ),
        End::Server(None) => disconnected(
            "The server gave no code".to_owned(),
            Tone::Plain,
            "The server closed the connection without a code.".to_owned(),
        ),
        End::Server(Some(frame)) => {
            let code = u16::from(frame.code);
            let (name, is_usual) = meaning(code);
            let reason = if frame.reason.is_empty() {
                String::new()
            } else {
                format!(", {}", frame.reason)
            };
            let tone = if is_usual { Tone::Plain } else { Tone::Caution };
            let text = format!("The server closed the connection with the code {code} ({name}).");
            disconnected(format!("{code} {name}{reason}"), tone, text)
        }
        End::Failed(error) => {
            let text = failure(&error);
            Event::new(Direction::Failed, text.clone()).content(Report::new().note(Tone::Bad, text))
        }
    }
}

fn failure(error: &SocketError) -> String {
    match error {
        SocketError::Protocol(ProtocolError::ResetWithoutClosingHandshake)
        | SocketError::Io(_)
        | SocketError::ConnectionClosed => {
            "The server ended the connection without a close message.".to_owned()
        }
        SocketError::Capacity(CapacityError::MessageTooLong { .. }) => {
            let limit = format::bytes(MESSAGE_LIMIT as u64);
            format!("The server sent a message that is longer than {limit}.")
        }
        SocketError::Utf8(_) => "The server sent a text that is not UTF-8.".to_owned(),
        error => format!("The connection failed: {error}."),
    }
}

/// Returns the name of a close code, and whether the code is usual. The registry of IANA
/// defines the names.
fn meaning(code: u16) -> (&'static str, bool) {
    match code {
        1000 => ("Normal closure", true),
        1001 => ("Going away", true),
        1002 => ("Protocol error", false),
        1003 => ("Unsupported data", false),
        1005 => ("No status", true),
        1007 => ("Invalid data", false),
        1008 => ("Policy violation", false),
        1009 => ("Message too big", false),
        1010 => ("Missing extension", false),
        1011 => ("Internal error", false),
        1012 => ("Service restart", true),
        1013 => ("Try again later", false),
        1014 => ("Bad gateway", false),
        3000 => ("Unauthorized", false),
        3003 => ("Forbidden", false),
        3008 => ("Timeout", false),
        _ if (3000..4000).contains(&code) => ("Code of a library", false),
        _ if (4000..5000).contains(&code) => ("Code of the application", false),
        _ => ("Unknown code", false),
    }
}
