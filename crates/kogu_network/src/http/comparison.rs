//! Comparisons with the cURL of macOS. The program sends its requests only to `127.0.0.1`.

use kogu_tool::testing;

use super::*;
use crate::testing::{Server, run_curl};

const HELLO: &str = "HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello";

/// The first line, the sorted headers, and the body of a request.
type Parts = (String, Vec<String>, String);

/// Divides a request. The name of the program is different in all cases.
fn parts(request: &str) -> Parts {
    let (head, body) = request.split_once("\r\n\r\n").unwrap();
    let (line, headers) = head.split_once("\r\n").unwrap();
    let mut headers: Vec<_> = headers
        .lines()
        .map(|line| {
            let (name, value) = line.split_once(':').unwrap();
            format!("{}: {}", name.to_lowercase(), value.trim())
        })
        .filter(|line| !line.starts_with("user-agent: curl/") && !line.contains(": Kogu/"))
        .collect();
    headers.sort_unstable();
    (line.to_owned(), headers, body.to_owned())
}

/// Sends the request with Kogu and with the generated command, and compares both.
fn check_code(input: Input, variables: &[(&str, &str)]) -> Parts {
    let server = Server::with_texts(&[HELLO, HELLO]);
    let url = input
        .text("url")
        .replace("SERVER", &server.address.to_string());
    let input = input.with("url", url);
    testing::run(&Http, input.clone()).unwrap();
    let mut input = input.with_choice("to", "curl");
    input.set_mode(CODE);
    let report = testing::run(&Http, input).unwrap();
    let command = report.first_text();
    run_curl(command, variables);
    let requests = server.requests();
    assert_eq!(requests.len(), 2, "{command}");
    assert_eq!(parts(&requests[0]), parts(&requests[1]), "{command}");
    parts(&requests[1])
}

#[test]
fn a_generated_command_sends_the_same_request() {
    let get = |url: &str| Input::new(REQUEST).with("url", url);
    let found = check_code(get("http://SERVER/?filter[name]=x&a[]=1"), &[]);
    assert_eq!(found.0, "GET /?filter[name]=x&a[]=1 HTTP/1.1");
    let found = check_code(get("http://SERVER/[1-3]?q={a,b}"), &[]);
    assert_eq!(found.0, "GET /[1-3]?q={a,b} HTTP/1.1");
    let headers = vec![
        Pair::new("PRIVATE-TOKEN", "one"),
        Pair::new("Token", "two"),
        Pair::new("X.Session", "three"),
        Pair::new("X-Empty", ""),
        Pair::new("X-Text", "it's \"$HOME\" `a`"),
    ];
    let input = get("http://SERVER/")
        .with_choice("method", "PATCH")
        .with("headers", headers)
        .with_choice("authentication", "bearer")
        .with("token", "four")
        .with_choice("body_kind", "text")
        .with("body", "値 {a,b} @file\n");
    let variables = [
        ("PRIVATE_TOKEN", "one"),
        ("TOKEN_2", "two"),
        ("X_SESSION", "three"),
        ("TOKEN", "four"),
    ];
    let found = check_code(input, &variables);
    assert_eq!(found.2, "値 {a,b} @file\n");
}

#[test]
fn a_generated_command_decompresses_the_answer() {
    // `gzip -n` wrote the bytes.
    let body = data_encoding::HEXLOWER
        .decode(b"1f8b0800000000000003cb48cdc9c957c84090008088f9e511000000")
        .unwrap();
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    let server = Server::new(vec![[head.as_bytes(), &body].concat()]);
    let command = format!("curl --compressed http://{}/", server.address);
    let mut input = Http
        .receive(&command.as_str().into())
        .unwrap()
        .with_choice("to", "curl");
    input.set_mode(CODE);
    let report = testing::run(&Http, input).unwrap();
    assert_eq!(run_curl(report.first_text(), &[]), "hello hello hello");
    // The version of macOS sends only the methods that it can decompress.
    assert!(server.requests()[0].contains("Accept-Encoding: deflate, gzip\r\n"));
}

#[test]
fn a_pasted_command_sends_the_same_request() {
    let commands = [
        "--data-urlencode 'a@b=c d' --data-urlencode 'c=ü &' --data-urlencode '=x y' --data-urlencode 'p q'",
        "-u a:hunter2 -H 'Authorization: Bearer abc'",
        "-u a:hunter2 --oauth2-bearer abc",
        "--oauth2-bearer abc -H 'Authorization: Basic YTo='",
        "-H 'Authorization: Basic abc!' -u a:b",
        "-u a:hunter2 -H 'X-API-Key: abc'",
        "-b a=1 -b b=2",
        "-b a=1 -H 'Cookie: z=9'",
        "-A one -A two -e first -e 'http://r;auto'",
        "-A one -H 'User-Agent: two' -e one -H 'Referer: two'",
        "-d a=1 --json '{}' -d b=2",
        "-d ''",
        "-G -d a=1 -d 'b=x+y'",
        "-G --json 1",
        "-G --json 1 -H 'Accept: a/b' -H 'content-type: c/d'",
        "-G --json 1 -H 'Content-Type:'",
        "--url-query 'a@b=c d' --url-query '+x=y%20z'",
        "-X PUT --data-raw '@a' -H 'Content-Type: text/plain'",
        "-g --etag-save /dev/null --retry 0 -sSN --http1.1",
    ];
    for options in commands {
        let server = Server::with_texts(&[HELLO, HELLO]);
        let value = if options.starts_with("-g") {
            "[1-2]"
        } else {
            ""
        };
        let command = format!("curl {options} 'http://{}/a?b={value}'", server.address);
        run_curl(&command, &[]);
        let input = Http.receive(&command.as_str().into()).unwrap();
        assert_eq!(input.text("unsupported"), "", "{command}");
        testing::run(&Http, input).unwrap();
        let requests = server.requests();
        let mut expected = parts(&requests[0]);
        for header in &mut expected.1 {
            // Both separators are correct, and RFC 6265 requires the space from a client.
            if header.starts_with("cookie: ") {
                *header = header.replace(';', "; ");
            }
        }
        assert_eq!(parts(&requests[1]), expected, "{command}");
    }
}
