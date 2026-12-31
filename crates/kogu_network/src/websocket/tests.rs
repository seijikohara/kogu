use std::{
    sync::mpsc::{Receiver, channel},
    time::Duration,
};

use futures_util::{SinkExt as _, StreamExt as _};
use kogu_tool::{Pair, Part, Tone, testing};
use tokio::net::TcpListener;
use tokio_tungstenite::{
    WebSocketStream, accept_hdr_async,
    tungstenite::{
        Message,
        handshake::server::{Request, Response},
        protocol::CloseFrame,
    },
};

use super::*;
use crate::testing::Server;

/// The longest time that a test waits for an event.
const PATIENCE: Duration = Duration::from_secs(10);

/// Starts a server for one connection, and returns its URL. The server accepts the protocol
/// `chat` and sends the header `X-Token` back as `X-Echo`.
fn serve<F: Future<Output = ()> + Send + 'static>(
    act: impl FnOnce(WebSocketStream<tokio::net::TcpStream>) -> F + Send + 'static,
) -> String {
    let runtime = runtime::runtime().unwrap();
    let listener = runtime.block_on(TcpListener::bind("127.0.0.1:0")).unwrap();
    let address = listener.local_addr().unwrap();
    runtime.spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let answer = |request: &Request, mut response: Response| {
            if let Some(token) = request.headers().get("x-token") {
                response.headers_mut().insert("x-echo", token.clone());
            }
            if request.headers().contains_key("sec-websocket-protocol") {
                let chat = "chat".parse().unwrap();
                response
                    .headers_mut()
                    .insert("sec-websocket-protocol", chat);
            }
            Ok(response)
        };
        act(accept_hdr_async(stream, answer).await.unwrap()).await;
    });
    format!("ws://{address}/socket")
}

fn start(input: Input) -> Result<(Box<dyn Session>, Receiver<Event>), Problem> {
    let (sender, receiver) = channel();
    let events = EventSink::new(move |event| {
        let _ = sender.send(event);
    });
    let input = testing::complete(&WebSocket, input);
    let session = WebSocket.start(&input, events, &Control::default())?;
    Ok((session, receiver))
}

fn at(url: impl Into<String>) -> Input {
    Input::new("").with("url", url.into())
}

fn next(events: &Receiver<Event>) -> Event {
    events.recv_timeout(PATIENCE).unwrap()
}

#[test]
fn both_sides_exchange_messages_until_the_user_stops() {
    let url = serve(|mut socket| async move {
        while let Some(Ok(message)) = socket.next().await {
            if message.is_text() {
                socket.send(message).await.unwrap();
                socket.send(Message::binary(vec![0, 1])).await.unwrap();
            }
        }
    });
    let input = at(url.clone())
        .with("headers", vec![Pair::new("X-Token", "abc")])
        .with("protocols", "chat, v2");
    let (mut session, events) = start(input).unwrap();
    let event = next(&events);
    assert_eq!(event.direction, Direction::State);
    assert_eq!(event.title, "Connected");
    assert_eq!(event.content.fact("Protocol"), Some("chat"));
    assert_eq!(event.content.fact("URL"), Some(url.as_str()));
    let headers = format!("{:?}", event.content);
    assert!(headers.contains("x-echo"), "{headers}");

    assert!(session.is_active());
    session.send("{\"a\":\n1}").unwrap();
    let event = next(&events);
    assert_eq!(event.direction, Direction::Sent);
    assert_eq!(event.title, "{\"a\": 1}");
    assert_eq!(event.detail, "8 bytes");
    let event = next(&events);
    assert_eq!(event.direction, Direction::Received);
    assert_eq!(event.content.first_text(), "{\n  \"a\": 1\n}");
    let event = next(&events);
    assert_eq!(
        (event.title.as_str(), event.detail.as_str()),
        ("Binary message", "2 bytes")
    );
    assert!(matches!(event.content.parts[0], Part::Bytes(_)));

    drop(session);
    let event = next(&events);
    assert_eq!(event.direction, Direction::State);
    assert_eq!(
        (event.title.as_str(), event.detail.as_str()),
        ("Disconnected", "Kogu closed the connection")
    );
    assert!(events.recv_timeout(PATIENCE).is_err());
}

#[test]
fn the_server_can_close_the_connection_with_a_reason() {
    let url = serve(|mut socket| async move {
        for _ in 0..3 {
            socket.send(Message::Ping("a".into())).await.unwrap();
            let answer = socket.next().await.unwrap().unwrap();
            assert_eq!(answer, Message::Pong("a".into()));
        }
        let frame = CloseFrame {
            code: 1008.into(),
            reason: "no token".into(),
        };
        socket.close(Some(frame)).await.unwrap();
        while let Some(Ok(_)) = socket.next().await {}
    });
    let (mut session, events) = start(at(url)).unwrap();
    assert_eq!(next(&events).title, "Connected");
    let event = next(&events);
    assert_eq!(event.title, "Answered 3 pings");
    let event = next(&events);
    assert_eq!(event.title, "Disconnected");
    assert_eq!(event.detail, "1008 Policy violation, no token");
    let Part::Note(note) = &event.content.parts[0] else {
        panic!("{event:?}");
    };
    assert_eq!(note.tone, Tone::Caution);
    assert!(events.recv_timeout(PATIENCE).is_err());
    assert!(!session.is_active());
    assert!(session.send("a").is_err());
}

#[test]
fn a_broken_connection_is_a_failure() {
    let url = serve(|socket| async move { drop(socket) });
    let (session, events) = start(at(url)).unwrap();
    assert_eq!(next(&events).title, "Connected");
    let event = next(&events);
    assert_eq!(event.direction, Direction::Failed);
    assert_eq!(
        event.title,
        "The server ended the connection without a close message."
    );
    assert!(events.recv_timeout(PATIENCE).is_err());
    assert!(!session.is_active());
}

#[test]
fn a_server_without_a_websocket_is_a_problem() {
    let server = Server::with_texts(&["HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n"]);
    let input = at(format!("ws://a:b@{}/", server.address));
    let problem = start(input).unwrap_err();
    assert_eq!(
        problem.message,
        format!(
            "{} did not open a WebSocket. It answered with 403 Forbidden.",
            server.address
        )
    );
    let request = server.requests().remove(0).to_lowercase();
    // `printf a:b | base64` returns `YTpi`.
    assert!(
        request.contains("authorization: basic ytpi\r\n"),
        "{request}"
    );

    let problem = |input: Input| start(input).unwrap_err();
    assert_eq!(problem(at("https://example.com")).field, Some("url"));
    let headers = vec![Pair::new("Upgrade", "x")];
    let wrong = problem(at("ws://127.0.0.1:9").with("headers", headers));
    assert_eq!(wrong.field, Some("headers"));
    let wrong = problem(at("ws://127.0.0.1:9").with("protocols", "a b"));
    assert_eq!(wrong.field, Some("protocols"));
}

#[test]
fn the_start_page_knows_the_schemes() {
    let found = |text: &str| WebSocket.recognize(Clip::Text(text));
    let socket = found("wss://a:hunter2@example.com/socket").unwrap();
    assert_eq!(socket.confidence, Confidence::Certain);
    assert_eq!(socket.description, "WebSocket, example.com");
    assert_eq!(found("ws://"), None);
    assert_eq!(found("ws://example.com a"), None);
    assert_eq!(found("https://example.com"), None);
}
