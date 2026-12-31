use std::{
    io::{Read as _, Write as _},
    net::TcpStream,
    sync::mpsc::{Receiver, channel},
    time::Duration,
};

use kogu_tool::{Part, testing};

use super::*;
use crate::testing::run_curl;

/// The longest time that a test waits for an event.
const PATIENCE: Duration = Duration::from_secs(10);

struct Receiving {
    session: Box<dyn Session>,
    events: Receiver<Event>,
    address: String,
}

fn start(input: Input) -> Receiving {
    let (sender, events) = channel();
    let sink = EventSink::new(move |event| {
        let _ = sender.send(event);
    });
    let input = testing::complete(&Webhook, input);
    let session = Webhook.start(&input, sink, &Control::default()).unwrap();
    let event = events.recv_timeout(PATIENCE).unwrap();
    assert_eq!(event.direction, Direction::State);
    let url = event.content.fact("URL").unwrap();
    assert_eq!(event.title, format!("Listening on {url}"));
    let address = url
        .trim_start_matches("http://")
        .trim_end_matches('/')
        .to_owned();
    assert!(address.starts_with("127.0.0.1:"), "{address}");
    Receiving {
        session,
        events,
        address,
    }
}

impl Receiving {
    fn next(&self) -> Event {
        self.events.recv_timeout(PATIENCE).unwrap()
    }

    /// Sends bytes on a new connection, and returns the answer.
    fn ask(&self, request: &[u8]) -> String {
        let mut stream = TcpStream::connect(&self.address).unwrap();
        // The server can close the connection before the end of a long request.
        let _ = stream.write_all(request);
        let mut answer = Vec::new();
        let _ = stream.read_to_end(&mut answer);
        String::from_utf8_lossy(&answer).into_owned()
    }
}

fn rows<'a>(event: &'a Event, title: &str) -> Vec<Vec<&'a str>> {
    let table = event.content.parts.iter().find_map(|part| match part {
        Part::Table(table) if table.title == title => Some(table),
        _ => None,
    });
    let rows = table.unwrap().rows.iter();
    rows.map(|row| row.iter().map(|cell| cell.text.as_str()).collect())
        .collect()
}

#[test]
fn a_request_becomes_an_event_and_gets_the_answer() {
    let input = Input::new("")
        .with("status", 202)
        .with("content_type", "application/json")
        .with("body", "{\"ok\": true}");
    let server = start(input);
    let answer = server.ask(
        b"POST /orders/%E5%80%A4?a=1&b=x+y HTTP/1.1\r\nHost: hook.example.com\r\nX-Sign: it's\r\nContent-Type: application/json\r\nContent-Length: 7\r\nConnection: close\r\n\r\n{\"a\":1}",
    );
    assert!(answer.starts_with("HTTP/1.1 202 Accepted\r\n"), "{answer}");
    assert!(
        answer.contains("content-type: application/json\r\n"),
        "{answer}"
    );
    assert!(answer.ends_with("\r\n\r\n{\"ok\": true}"), "{answer}");

    let event = server.next();
    assert_eq!(event.direction, Direction::Received);
    assert_eq!(event.title, "POST /orders/%E5%80%A4?a=1&b=x+y");
    assert_eq!(event.detail, "7 bytes from 127.0.0.1");
    assert_eq!(event.content.fact("Method"), Some("POST"));
    assert_eq!(event.content.fact("Path"), Some("/orders/%E5%80%A4"));
    assert_eq!(rows(&event, "Query"), [["a", "1"], ["b", "x y"]]);
    assert_eq!(rows(&event, "Headers")[1], ["x-sign", "it's"]);
    assert_eq!(event.content.first_text(), "{\n  \"a\": 1\n}");
    let Some(Part::Text(command)) = event.content.parts.last() else {
        panic!("{event:?}");
    };
    assert_eq!(
        command.content,
        format!(
            "curl --request POST \\\n  'http://{}/orders/%E5%80%A4?a=1&b=x+y' \\\n  --header 'x-sign: it'\\''s' \\\n  --header 'content-type: application/json' \\\n  --data-raw '{{\"a\":1}}'\n",
            server.address
        )
    );

    assert!(server.session.is_active());
    let Receiving {
        session,
        events,
        address,
    } = server;
    drop(session);
    assert_eq!(events.recv_timeout(PATIENCE).unwrap().title, "Stopped");
    assert!(events.recv_timeout(PATIENCE).is_err());
    assert!(TcpStream::connect(address).is_err());
}

#[test]
fn a_command_sends_the_same_request_again() {
    let server = start(Input::new("").with("body", "hello"));
    let command = |event: &Event| match event.content.parts.last() {
        Some(Part::Text(text)) if text.title == "cURL" => text.content.clone(),
        _ => panic!("{event:?}"),
    };
    let headers = |event: &Event| {
        let mut rows = rows(event, "Headers");
        rows.retain(|row| !matches!(row[0], "host" | "connection"));
        rows.sort_unstable();
        rows.concat().join("\n")
    };
    for (line, start) in [
        (
            "GET /[1-3]?a[]=1&q={x,y}",
            "curl --globoff \\\n  --request GET \\\n",
        ),
        ("HEAD /a", "curl --head \\\n"),
        ("DELETE /a?b", "curl --request DELETE \\\n"),
    ] {
        let request = format!(
            "{line} HTTP/1.1\r\nHost: a\r\nAccept: a/b\r\nUser-Agent: c\r\nX-Empty:\r\nConnection: close\r\n\r\n"
        );
        server.ask(request.as_bytes());
        let first = server.next();
        assert_eq!(first.title, line);
        let command = command(&first);
        assert!(command.starts_with(start), "{command}");
        run_curl(&command, &[]);
        let second = server.next();
        assert_eq!(second.title, line, "{command}");
        assert_eq!(headers(&second), headers(&first), "{command}");
    }
}

#[test]
fn a_request_can_have_many_headers() {
    let server = start(Input::new(""));
    let headers: String = (0..498).map(|index| format!("X-{index}: a\r\n")).collect();
    let answer = server
        .ask(format!("GET / HTTP/1.1\r\nHost: a\r\nConnection: close\r\n{headers}\r\n").as_bytes());
    assert!(answer.starts_with("HTTP/1.1 200 OK\r\n"), "{answer}");
    assert_eq!(rows(&server.next(), "Headers").len(), 500);
}

#[test]
fn a_connection_can_send_several_requests() {
    let server = start(Input::new(""));
    let answer = server.ask(
        b"GET / HTTP/1.1\r\nHost: a\r\n\r\nPUT /form HTTP/1.1\r\nHost: a\r\nContent-Type: application/x-www-form-urlencoded\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n5\r\na=1+2\r\n0\r\n\r\n",
    );
    assert_eq!(answer.matches("HTTP/1.1 200 OK").count(), 2, "{answer}");
    let event = server.next();
    assert_eq!(
        (event.title.as_str(), event.detail.as_str()),
        ("GET /", "0 bytes from 127.0.0.1")
    );
    assert!(!format!("{:?}", event.content).contains("Query"));
    let event = server.next();
    assert_eq!(rows(&event, "Form"), [["a", "1 2"]]);
}

#[test]
fn a_status_without_a_body_stays_valid() {
    let server = start(Input::new("").with("status", 204).with("body", "x"));
    let answer = server.ask(b"DELETE /a HTTP/1.1\r\nHost: a\r\nConnection: close\r\n\r\n");
    assert!(
        answer.starts_with("HTTP/1.1 204 No Content\r\n"),
        "{answer}"
    );
    assert!(answer.ends_with("\r\n\r\n"), "{answer}");
}

#[test]
fn a_long_request_is_an_event_without_its_end() {
    let server = start(Input::new(""));
    let mut request = format!(
        "POST /big HTTP/1.1\r\nHost: a\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
        BODY_LIMIT + 1
    )
    .into_bytes();
    request.resize(request.len() + BODY_LIMIT + 1, b'a');
    server.ask(&request);
    let event = server.next();
    let Part::Note(note) = &event.content.parts[0] else {
        panic!("{event:?}");
    };
    assert_eq!(note.tone, Tone::Bad);
    assert_eq!(event.content.first_text().len(), BODY_LIMIT);
    assert!(
        !event
            .content
            .parts
            .iter()
            .any(|part| matches!(part, Part::Text(text) if text.title == "cURL"))
    );
}

#[test]
fn a_binary_body_is_no_command() {
    let server = start(Input::new(""));
    server.ask(
        b"POST / HTTP/1.1\r\nHost: a\r\nConnection: close\r\nContent-Length: 2\r\n\r\n\x00\xff",
    );
    let event = server.next();
    assert!(
        event
            .content
            .parts
            .iter()
            .any(|part| matches!(part, Part::Bytes(_)))
    );
    assert_eq!(event.content.first_text(), "");
}

#[test]
fn the_server_stops_after_the_last_event() {
    let server = start(Input::new(""));
    let mut request = "GET /a HTTP/1.1\r\nHost: a\r\n\r\n".repeat(EVENT_LIMIT - 1);
    request.push_str("GET /b HTTP/1.1\r\nHost: a\r\nConnection: close\r\n\r\n");
    let answer = server.ask(request.as_bytes());
    assert_eq!(answer.matches("HTTP/1.1 200 OK").count(), EVENT_LIMIT);
    for _ in 0..EVENT_LIMIT {
        assert_eq!(server.next().direction, Direction::Received);
    }
    let event = server.next();
    assert_eq!(event.title, "Stopped");
    assert_eq!(event.detail, "1,000 requests");
    assert!(server.events.recv_timeout(PATIENCE).is_err());
    assert!(!server.session.is_active());
}

#[test]
fn a_used_port_is_a_problem() {
    let server = start(Input::new(""));
    let port: i64 = server.address.split(':').nth(1).unwrap().parse().unwrap();
    let input = testing::complete(&Webhook, Input::new("").with("port", port));
    let events = EventSink::new(|_| {});
    let problem = Webhook
        .start(&input, events, &Control::default())
        .unwrap_err();
    assert_eq!(
        problem.message,
        format!("Another program uses the port {port}.")
    );
    assert_eq!(problem.field, Some("port"));
}

#[test]
fn a_server_for_the_network_has_a_warning() {
    // The test opens no port on the network.
    let lan = "192.0.2.7".parse().ok();
    let event = started(8080, Reach::Network(lan));
    assert_eq!(event.title, "Listening on http://192.0.2.7:8080/");
    assert_eq!(
        event.content.fact("URL on this Mac"),
        Some("http://127.0.0.1:8080/")
    );
    let Part::Note(note) = &event.content.parts[0] else {
        panic!("{event:?}");
    };
    assert_eq!(note.tone, Tone::Caution);
    let event = started(8080, Reach::Network(None));
    assert_eq!(event.title, "Listening on http://127.0.0.1:8080/");
}

#[test]
fn the_server_stops_after_much_data() {
    let server = start(Input::new(""));
    let mut request = format!(
        "POST / HTTP/1.1\r\nHost: a\r\nConnection: close\r\nContent-Length: {BODY_LIMIT}\r\n\r\n"
    )
    .into_bytes();
    request.resize(request.len() + BODY_LIMIT, b'a');
    let amount = TOTAL_LIMIT / BODY_LIMIT;
    for _ in 0..amount {
        assert!(server.ask(&request).starts_with("HTTP/1.1 200 OK"));
        assert_eq!(server.next().direction, Direction::Received);
    }
    let event = server.next();
    assert_eq!(event.title, "Stopped");
    assert_eq!(event.detail, format!("{amount} requests"));
}
