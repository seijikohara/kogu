use std::{
    convert::Infallible,
    io::{Read as _, Write as _},
    thread,
    time::Duration,
};

use http_body_util::{BodyExt as _, Full};
use hyper::{body::Bytes, service::service_fn};
use hyper_util::rt::{TokioExecutor, TokioIo};
use kogu_tool::{Part, Table, testing};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

use super::*;
use crate::{
    testing::{Identity, Server},
    trust::Verifier,
};

const HELLO: &str = "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 5\r\n\r\nhello";

fn get(url: impl Into<String>) -> Input {
    Input::new(REQUEST).with("url", url.into())
}

fn send(input: Input) -> Result<Report, Problem> {
    testing::run(&Http, input)
}

fn notes(report: &Report) -> Vec<(Tone, &str)> {
    let notes = report.parts.iter().filter_map(|part| match part {
        Part::Note(note) => Some((note.tone, note.text.as_str())),
        _ => None,
    });
    notes.collect()
}

fn table<'a>(report: &'a Report, title: &str) -> Option<&'a Table> {
    report.parts.iter().find_map(|part| match part {
        Part::Table(table) if table.title.starts_with(title) => Some(table),
        _ => None,
    })
}

fn rows(table: &Table) -> Vec<Vec<&str>> {
    table
        .rows
        .iter()
        .map(|row| row.iter().map(|cell| cell.text.as_str()).collect())
        .collect()
}

#[test]
fn an_answer_has_its_status_its_times_and_its_body() {
    let server = Server::with_texts(&[
        "HTTP/1.1 201 Created\r\nContent-Type: application/json\r\nSet-Cookie: a=1; Path=/\r\nContent-Length: 7\r\n\r\n{\"a\":1}",
    ]);
    let url = format!("http://{}/orders?x=1#part", server.address);
    let report = send(get(url)).unwrap();
    assert_eq!(
        notes(&report),
        [(Tone::Good, "201 Created. The request was successful.")]
    );
    assert_eq!(report.first_text(), "{\n  \"a\": 1\n}");
    assert_eq!(report.fact("Version"), Some("HTTP/1.1"));
    assert_eq!(report.fact("Size"), Some("7 bytes"));
    assert_eq!(report.fact("Name lookup"), None);
    assert_eq!(report.fact("TLS"), None);
    assert!(report.fact("First byte").is_some());
    let expected = format!("http://{}/orders?x=1", server.address);
    assert_eq!(report.fact("URL"), Some(expected.as_str()));
    let headers = rows(table(&report, "Headers").unwrap());
    assert_eq!(headers[0], ["content-type", "application/json"]);
    let cookies = rows(table(&report, "Cookies").unwrap());
    assert_eq!(cookies, [["a", "1", "", "/", "", ""]]);
    assert!(table(&report, "Redirects").is_none());

    let request = &server.requests()[0];
    assert!(
        request.starts_with("GET /orders?x=1 HTTP/1.1\r\n"),
        "{request}"
    );
    let host = format!("host: {}\r\n", server.address);
    assert!(request.contains(&host), "{request}");
    assert!(request.contains("accept: */*\r\n"), "{request}");
    assert!(!request.contains("content-length"), "{request}");
}

#[test]
fn a_request_sends_the_headers_and_the_body() {
    let server = Server::with_texts(&[HELLO, HELLO, HELLO, HELLO]);
    let url = format!("http://{}/", server.address);
    let post = get(url).with_choice("method", "POST");
    let json = post
        .clone()
        .with_choice("body_kind", "json")
        .with("body", "{\"a\": \"値\"}")
        .with(
            "headers",
            vec![Pair::new("X-One", "値"), Pair::new("Accept", "a/b")],
        );
    send(json).unwrap();
    let form = post
        .clone()
        .with_choice("body_kind", "form")
        .with("form", vec![Pair::new("a b", "1&2"), Pair::new("c", "")]);
    send(form).unwrap();
    let text = post
        .clone()
        .with_choice("body_kind", "text")
        .with("body", "{a")
        .with(
            "headers",
            vec![Pair::new("content-type", "application/json")],
        );
    send(text).unwrap();
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.csv");
    std::fs::write(&file, "1,2").unwrap();
    let file = post
        .with_choice("body_kind", "file")
        .with("file", vec![file]);
    send(file).unwrap();

    let requests = server.requests();
    assert!(requests[0].contains("content-type: application/json\r\n"));
    assert!(requests[0].contains("x-one: 値\r\n") && requests[0].contains("accept: a/b\r\n"));
    assert!(!requests[0].contains("*/*"), "{}", requests[0]);
    // The text has 7 characters and 12 bytes.
    assert!(
        requests[0].contains("content-length: 12\r\n"),
        "{}",
        requests[0]
    );
    assert!(requests[0].ends_with("\r\n\r\n{\"a\": \"値\"}"));
    assert!(
        requests[1].ends_with("\r\n\r\na+b=1%262&c="),
        "{}",
        requests[1]
    );
    assert_eq!(requests[2].matches("content-type").count(), 1);
    assert!(
        requests[3].contains("content-type: text/csv\r\n"),
        "{}",
        requests[3]
    );
    assert!(requests[3].ends_with("\r\n\r\n1,2"));
}

#[test]
fn a_secret_reaches_only_the_server() {
    let server = Server::with_texts(&[HELLO, HELLO, HELLO, HELLO]);
    let url = format!("http://{}/", server.address);
    let inputs = [
        get(url.clone())
            .with_choice("authentication", "bearer")
            .with("token", "hunter2"),
        get(url.clone())
            .with_choice("authentication", "basic")
            .with("user", "Aladdin")
            .with("password", "open sesame"),
        get(url.clone())
            .with_choice("authentication", "key")
            .with("key", "hunter2"),
        get(url.replace("//", "//Aladdin:open%20sesame@")),
    ];
    for input in inputs {
        let report = send(input).unwrap();
        for part in &report.parts {
            let Part::Table(table) = part else { continue };
            assert!(!format!("{table:?}").contains("hunter2"));
            assert!(!format!("{table:?}").contains("QWxhZGRpb"));
        }
        let sent = rows(table(&report, "Sent headers").unwrap());
        assert!(sent.iter().any(|row| row[1] == "(hidden)"), "{sent:?}");
    }
    let requests = server.requests();
    assert!(requests[0].contains("authorization: Bearer hunter2\r\n"));
    // RFC 7617 contains the value for the name and the password.
    let basic = "authorization: Basic QWxhZGRpbjpvcGVuIHNlc2FtZQ==\r\n";
    assert!(requests[1].contains(basic), "{}", requests[1]);
    assert!(requests[2].contains("x-api-key: hunter2\r\n"));
    assert!(requests[3].contains(basic), "{}", requests[3]);
}

#[test]
fn a_redirect_to_another_server_loses_the_secret() {
    let second = Server::with_texts(&[HELLO]);
    let to_second = format!(
        "HTTP/1.1 302 Found\r\nLocation: http://{}/b#c\r\nContent-Length: 0\r\n\r\n",
        second.address
    );
    let to_a = "HTTP/1.1 307 Temporary Redirect\r\nLocation: /a\r\nContent-Length: 0\r\n\r\n";
    let first = Server::with_texts(&[to_a, &to_second]);
    let input = get(format!("http://{}/", first.address))
        .with_choice("method", "POST")
        .with_choice("body_kind", "text")
        .with("body", "x")
        .with(
            "headers",
            vec![Pair::new("Cookie", "a=1"), Pair::new("X-A", "b")],
        )
        .with_choice("authentication", "bearer")
        .with("token", "hunter2");
    let report = send(input.clone()).unwrap();
    let steps = rows(table(&report, "Redirects").unwrap());
    assert_eq!(steps.len(), 2);
    assert_eq!(steps[0][1], "307");
    assert_eq!(steps[1][3], format!("http://{}/b", second.address));
    assert!(notes(&report)[1].1.contains("another server"));

    let requests = first.requests();
    assert!(requests[1].starts_with("POST /a ") && requests[1].ends_with("\r\n\r\nx"));
    assert!(requests[1].contains("hunter2"));
    let request = &second.requests()[0];
    assert!(request.starts_with("GET /b HTTP/1.1"), "{request}");
    assert!(request.contains("x-a: b"), "{request}");
    for text in ["hunter2", "cookie", "content-"] {
        assert!(!request.contains(text), "{request}");
    }

    let server = Server::with_texts(&[to_a]);
    let input = input
        .with("url", format!("http://{}/", server.address))
        .with("follows_redirects", false);
    let report = send(input).unwrap();
    assert!(notes(&report)[0].1.starts_with("307 Temporary Redirect."));
}

#[test]
fn a_circle_of_redirects_ends() {
    let answer = "HTTP/1.1 301 Moved Permanently\r\nLocation: /\r\nContent-Length: 0\r\n\r\n";
    let server = Server::with_texts(&[answer; 11]);
    let report = send(get(format!("http://{}/", server.address))).unwrap();
    assert!(notes(&report).contains(&(Tone::Caution, "Kogu stopped after 10 redirects.")));
    assert_eq!(server.requests().len(), 11);
    let answer = "HTTP/1.1 301 Moved Permanently\r\nLocation: file:///etc/passwd\r\nContent-Length: 0\r\n\r\n";
    let server = Server::with_texts(&[answer]);
    let report = send(get(format!("http://{}/", server.address))).unwrap();
    assert!(notes(&report)[1].1.contains("file://"));
}

#[test]
fn a_compressed_body_has_both_sizes() {
    // `gzip -n` wrote the bytes.
    let body = data_encoding::HEXLOWER
        .decode(b"1f8b0800000000000003cb48cdc9c957c84090008088f9e511000000")
        .unwrap();
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    let server = Server::new(vec![[head.as_bytes(), &body].concat()]);
    let report = send(get(format!("http://{}/", server.address))).unwrap();
    assert_eq!(report.first_text(), "hello hello hello");
    assert_eq!(report.fact("Size"), Some("17 bytes"));
}

#[test]
fn a_long_answer_stops_at_the_limit() {
    let mut answer = b"HTTP/1.1 200 OK\r\n\r\n".to_vec();
    answer.resize(send::ANSWER_LIMIT + 100_000, 0);
    let server = Server::new(vec![answer]);
    let report = send(get(format!("http://{}/", server.address))).unwrap();
    assert_eq!(
        notes(&report)[1],
        (
            Tone::Caution,
            "The body is longer than 50.0 MB. The result contains only its start."
        )
    );
    assert_eq!(report.fact("Size"), Some("50.0 MB"));
}

#[test]
fn a_failed_connection_has_a_reason() {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let problem = send(get(format!("http://127.0.0.1:{port}/"))).unwrap_err();
    assert_eq!(
        problem.message,
        format!("127.0.0.1:{port} refused the connection.")
    );

    let server = Server::with_texts(&["SSH-2.0-OpenSSH_10.0\r\n"]);
    let problem = send(get(format!("http://{}/", server.address))).unwrap_err();
    assert!(
        problem.message.ends_with("did not answer with HTTP."),
        "{problem:?}"
    );

    let server = Server::with_texts(&["HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nabc"]);
    let report = send(get(format!("http://{}/", server.address))).unwrap();
    assert_eq!(notes(&report)[1].0, Tone::Bad);
    assert_eq!(report.first_text(), "abc");

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let _ = stream.read(&mut [0; 4096]);
        let _ = stream.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n");
    });
    let problem = send(get(format!("https://{address}/"))).unwrap_err();
    assert!(
        problem.message.ends_with("did not answer with TLS."),
        "{problem:?}"
    );
}

#[test]
fn a_silent_server_reaches_the_time_limit_and_the_user_can_cancel() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let input = get(url).with("timeout", 1);
    let problem = send(input.clone()).unwrap_err();
    assert!(
        problem.message.contains("could not get an answer"),
        "{problem:?}"
    );
    assert!(problem.message.ends_with("within 1.0 s."), "{problem:?}");

    let control = Control::default();
    let copy = control.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(50));
        copy.cancel();
    });
    let input = testing::complete(&Http, input.with("timeout", 600));
    assert!(Http.run(&input, &control).unwrap_err().is_canceled());
}

/// Starts a server with TLS that answers one request, and returns the port.
fn secure_server(identity: &Identity, protocols: &[&str]) -> u16 {
    let acceptor = TlsAcceptor::from(identity.server(protocols));
    let runtime = runtime::runtime().unwrap();
    let listener = runtime.block_on(TcpListener::bind("127.0.0.1:0")).unwrap();
    let port = listener.local_addr().unwrap().port();
    runtime.spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let Ok(stream) = acceptor.accept(stream).await else {
            return;
        };
        let is_http2 = stream.get_ref().1.alpn_protocol() == Some(b"h2");
        let service = service_fn(
            |request: hyper::Request<hyper::body::Incoming>| async move {
                let line = format!("{} {}", request.method(), request.uri());
                let body = request.into_body().collect().await.unwrap().to_bytes();
                let text = format!("{line} {}", String::from_utf8_lossy(&body));
                Ok::<_, Infallible>(hyper::Response::new(Full::new(Bytes::from(text))))
            },
        );
        let stream = TokioIo::new(stream);
        if is_http2 {
            let builder = hyper::server::conn::http2::Builder::new(TokioExecutor::new());
            let _ = builder.serve_connection(stream, service).await;
        } else {
            let builder = hyper::server::conn::http1::Builder::new();
            let _ = builder.serve_connection(stream, service).await;
        }
    });
    port
}

fn send_with(input: Input, verifier: Verifier) -> Result<Report, Problem> {
    let request = Request::read(&testing::complete(&Http, input))?;
    let control = Control::default();
    let answer = runtime::run(&control, send::send(request.clone(), verifier, &control))?;
    Ok(result::report(&request, answer))
}

#[test]
fn a_secure_server_selects_the_version_of_http() {
    let identity = Identity::new(&["localhost"], (2027, 6, 1));
    for (protocols, version) in [(&["h2", "http/1.1"][..], "HTTP/2"), (&[], "HTTP/1.1")] {
        let port = secure_server(&identity, protocols);
        let input = get(format!("https://localhost:{port}/a?b"))
            .with_choice("method", "PUT")
            .with_choice("body_kind", "text")
            .with("body", "x")
            .with("headers", vec![Pair::new("Connection", "keep-alive")]);
        let report = send_with(input, trust::with_root(identity.root.clone())).unwrap();
        assert_eq!(report.fact("Version"), Some(version));
        assert_eq!(report.fact("TLS"), Some("TLS 1.3"));
        assert!(report.fact("Name lookup").is_some());
        let url = if version == "HTTP/2" {
            format!("https://localhost:{port}/a?b")
        } else {
            "/a?b".to_owned()
        };
        assert_eq!(report.first_text(), format!("PUT {url} x"));
    }
}

#[test]
fn an_unknown_authority_stops_the_request_unless_the_user_permits_it() {
    let identity = Identity::new(&["localhost"], (2027, 6, 1));
    let port = secure_server(&identity, &[]);
    let input = get(format!("https://localhost:{port}/"));
    let problem = send(input).unwrap_err();
    assert!(
        problem.message.contains("macOS does not trust"),
        "{problem:?}"
    );
    assert!(
        problem.message.ends_with("Kogu sent no data."),
        "{problem:?}"
    );

    let port = secure_server(&identity, &[]);
    let input = get(format!("https://localhost:{port}/")).with("checks_certificate", false);
    let report = send(input).unwrap();
    assert_eq!(notes(&report)[1].0, Tone::Bad);
    assert!(
        notes(&report)[1]
            .1
            .starts_with("Kogu did not check the certificate.")
    );
}

#[test]
fn a_wrong_field_has_a_place() {
    let problem = |input: Input| send(input).unwrap_err();
    let wrong = problem(get("ftp://example.com/"));
    assert_eq!(wrong.field, Some("url"));
    assert_eq!(problem(get("https://")).field, Some("url"));
    assert_eq!(problem(get("http://a:99999/")).field, Some("url"));
    let headers = vec![Pair::new("a b", "hunter2")];
    let wrong = problem(get("http://127.0.0.1/").with("headers", headers));
    assert_eq!(wrong.message, "\"a b\" is not a name of a header.");
    let input = get("http://127.0.0.1/")
        .with_choice("authentication", "bearer")
        .with("token", "hunter2\nx");
    let wrong = problem(input);
    assert_eq!(wrong.field, Some("token"));
    assert!(!wrong.message.contains("hunter2"), "{wrong:?}");
}

#[test]
fn a_url_without_a_scheme_gets_one() {
    let url = |text: &str| {
        let input = testing::complete(&Http, get(text));
        Request::read(&input).unwrap().url.to_string()
    };
    assert_eq!(url("example.com/a"), "https://example.com/a");
    assert_eq!(url("localhost:3000"), "http://localhost:3000/");
    assert_eq!(url("[::1]:80/a"), "http://[::1]/a");
    assert_eq!(
        url("localhost.example.com"),
        "https://localhost.example.com/"
    );
    assert_eq!(
        url(" http://例え.example.com/値 "),
        "http://xn--r8jz45g.example.com/%E5%80%A4"
    );
}

/// Returns the fields of a command for the comparison.
fn import(command: &str) -> Input {
    let found = Http.recognize(Clip::Text(command)).unwrap();
    assert_eq!(found.confidence, Confidence::Certain);
    assert_eq!(Http.receive(command).as_ref(), Some(&found.input));
    found.input
}

fn headers(input: &Input) -> Vec<(&str, &str)> {
    input.pairs("headers").collect()
}

#[test]
fn a_command_of_a_browser_fills_the_fields() {
    // Chrome writes the form for "Copy as cURL". The values are invented.
    let input = import(
        r#"curl 'https://shop.example.com/api/cart?x=1&y=2' \
  -H 'accept: application/json' \
  -H 'authorization: Bearer hunter2' \
  -H 'content-type: application/json' \
  -b 'session=abc; lang=ja' \
  -H 'sec-ch-ua: "Chromium";v="143"' \
  --data-raw $'{"name":"it\'s \u5024"}' \
  --compressed"#,
    );
    assert_eq!(input.mode(), REQUEST);
    assert_eq!(input.choice("method"), "POST");
    assert_eq!(
        input.text("url"),
        "https://shop.example.com/api/cart?x=1&y=2"
    );
    assert_eq!(input.choice("authentication"), "bearer");
    assert_eq!(input.text("token"), "hunter2");
    assert_eq!(input.choice("body_kind"), "json");
    assert_eq!(input.text("body"), "{\"name\":\"it's 値\"}");
    assert_eq!(
        headers(&input),
        [
            ("accept", "application/json"),
            ("Cookie", "session=abc; lang=ja"),
            ("sec-ch-ua", "\"Chromium\";v=\"143\""),
            ("Accept-Encoding", "gzip, deflate, br, zstd"),
        ]
    );
    assert!(!input.is_on("follows_redirects"));
    assert_eq!(input.text("ignored"), "");
}

#[test]
fn the_options_of_a_command_change_the_fields() {
    let input = import("curl -sSLkXDELETE -m2.5 -uAladdin:open:sesame example.com/a");
    assert_eq!(input.choice("method"), "DELETE");
    assert_eq!(input.text("url"), "http://example.com/a");
    assert_eq!(input.text("password"), "open:sesame");
    assert_eq!(input.number("timeout"), 3);
    assert!(input.is_on("follows_redirects") && !input.is_on("checks_certificate"));

    let input = import("curl -d a=1 -d 'b=x y' --data-urlencode 'c=ü &' https://example.com");
    assert_eq!(input.choice("body_kind"), "text");
    // `curl --trace-ascii - …` shows the body.
    assert_eq!(input.text("body"), "a=1&b=x y&c=%C3%BC%20%26");
    assert_eq!(
        headers(&input),
        [("Content-Type", "application/x-www-form-urlencoded")]
    );

    let input = import("curl -d a=1 -d b=x+y https://example.com");
    assert_eq!(input.choice("body_kind"), "form");
    let form: Vec<_> = input.pairs("form").collect();
    assert_eq!(form, [("a", "1"), ("b", "x y")]);

    let input = import("curl -G -d q=1 'https://example.com/?a=2#b'");
    assert_eq!(input.choice("method"), "GET");
    assert_eq!(input.text("url"), "https://example.com/?a=2&q=1#b");
    assert_eq!(input.choice("body_kind"), "");

    let input =
        import("curl --json '{}' -H 'X-Api-Key: hunter2' -H 'A;' -H 'B:' https://example.com");
    assert_eq!(input.choice("body_kind"), "json");
    assert_eq!(input.text("key"), "hunter2");
    assert_eq!(headers(&input), [("A", ""), ("Accept", "application/json")]);

    let input = import(
        "curl -I https://example.com -H 'Authorization: Basic QWxhZGRpbjpvcGVuIHNlc2FtZQ=='",
    );
    assert_eq!(input.choice("method"), "HEAD");
    assert_eq!(
        (input.text("user"), input.text("password")),
        ("Aladdin", "open sesame")
    );
    let input = import("curl -T a.txt https://example.com");
    assert_eq!(
        (input.choice("method"), input.choice("body_kind")),
        ("PUT", "file")
    );
}

#[test]
fn a_note_names_the_ignored_parts_of_a_command() {
    let server = Server::with_texts(&[HELLO]);
    let input = import(&format!(
        "curl --proxy http://a:hunter2@b -E cert.pem --retry 3 --unknown -o out.txt \"http://{}/$NAME\" | jq .",
        server.address
    ));
    let report = send(input).unwrap();
    let (tone, text) = *notes(&report).last().unwrap();
    assert_eq!(tone, Tone::Caution);
    assert_eq!(
        text,
        "Kogu did not use some parts of the cURL command: --proxy, -E, --retry, --unknown, $NAME (a variable), the text after the command."
    );
}

#[test]
fn the_start_page_knows_commands_and_urls() {
    let found = |text: &str| Http.recognize(Clip::Text(text));
    let command = found("curl -u a:hunter2 https://b:hunter2@example.com/hunter2").unwrap();
    assert_eq!(command.description, "cURL command, GET example.com");
    let url = found("https://example.com/a?b=1").unwrap();
    assert_eq!(url.confidence, Confidence::Possible);
    assert_eq!(url.description, "URL to request, example.com");
    for text in [
        "curl",
        "curl is a program",
        "curl --help",
        "curl 'https://example.com",
        "curly https://example.com",
        "ftp://example.com",
        "https://example.com and more",
        "example.com",
    ] {
        assert_eq!(found(text), None, "{text}");
    }
    assert_eq!(found(&format!("https://{}", "a".repeat(10_000_000))), None);
}

/// Returns the example request with a changed field.
fn code(language: &'static str, change: impl Fn(Input) -> Input) -> String {
    let input = Http.example(CODE).unwrap().with_choice("to", language);
    let report = testing::run(&Http, change(input)).unwrap();
    assert!(!format!("{:?}", report.parts).contains("example-token"));
    let code = report.first_text().to_owned();
    assert!(
        !code.contains("example-token") && !code.contains("hunter2"),
        "{code}"
    );
    code
}

#[test]
fn a_shell_command_sends_the_same_request() {
    assert_eq!(
        code("curl", |input| input),
        r#"curl https://api.example.com/orders \
  --header "Authorization: Bearer $TOKEN" \
  --header 'Accept: application/json' \
  --header 'Content-Type: application/json' \
  --data-raw '{"item": "tea", "amount": 2}' \
  --location
"#
    );
    let command = code("curl", |input| {
        input
            .with_choice("method", "GET")
            .with_choice("authentication", "basic")
            .with("user", "a$b")
            .with("password", "hunter2")
            .with(
                "headers",
                vec![Pair::new("Cookie", "hunter2"), Pair::new("A", "")],
            )
            .with_choice("body_kind", "file")
            .with("file", vec![std::path::PathBuf::from("/tmp/a b.json")])
            .with("follows_redirects", false)
            .with("checks_certificate", false)
    });
    assert_eq!(
        command,
        r#"curl --request GET \
  https://api.example.com/orders \
  --user "a\$b:$PASSWORD" \
  --header "Cookie: $COOKIE" \
  --header 'A;' \
  --header 'Content-Type: application/json' \
  --data-binary '@/tmp/a b.json' \
  --insecure
"#
    );
    assert_eq!(
        code("httpie", |input| input),
        r#"http --follow \
  --raw '{"item": "tea", "amount": 2}' \
  POST https://api.example.com/orders \
  "Authorization:Bearer $TOKEN" \
  Accept:application/json \
  Content-Type:application/json
"#
    );
}

#[test]
fn a_program_sends_the_same_request() {
    let key = |input: Input| {
        input
            .with_choice("authentication", "key")
            .with("key", "hunter2")
            .with_choice("body_kind", "text")
            .with("body", "値\n\"")
            .with("follows_redirects", false)
    };
    assert_eq!(
        code("javascript", key),
        r#"const response = await fetch("https://api.example.com/orders", {
  method: "POST",
  headers: {
    "Accept": "application/json",
    "X-API-Key": process.env.API_KEY,
    "Content-Type": "text/plain; charset=utf-8",
  },
  body: "値\n\"",
  redirect: "manual",
});
console.log(response.status, await response.text());
"#
    );
    assert_eq!(
        code("python", key),
        r#"import os

import requests

response = requests.request(
    "POST",
    "https://api.example.com/orders",
    headers={
        "Accept": "application/json",
        "X-API-Key": os.environ["API_KEY"],
        "Content-Type": "text/plain; charset=utf-8",
    },
    data="値\n\"".encode(),
    allow_redirects=False,
)
print(response.status_code, response.text)
"#
    );
    let program = code("go", key);
    assert!(
        program.contains("strings.NewReader(\"値\\n\\\"\")"),
        "{program}"
    );
    assert!(program.contains("request.Header.Add(\"X-API-Key\", os.Getenv(\"API_KEY\"))"));
    let program = code("rust", key);
    assert!(program.contains(".header(\"X-API-Key\", std::env::var(\"API_KEY\")?)"));
    assert!(program.contains(".body(\"値\\n\\\"\")"), "{program}");
}
