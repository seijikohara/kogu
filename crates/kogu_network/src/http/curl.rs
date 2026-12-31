//! The cURL commands that the user pastes.

use kogu_tool::{Input, Pair, Value};
use url::Url;

use super::{METHODS, REQUEST, TIMEOUT_LIMIT, request::KEY_HEADER};
use crate::shell;

/// The short options of cURL that have a meaning for Kogu, and their long names.
const SHORT: &[(char, &str)] = &[
    ('A', "user-agent"),
    ('F', "form"),
    ('G', "get"),
    ('H', "header"),
    ('I', "head"),
    ('L', "location"),
    ('T', "upload-file"),
    ('X', "request"),
    ('b', "cookie"),
    ('d', "data"),
    ('e', "referer"),
    ('k', "insecure"),
    ('m', "max-time"),
    ('u', "user"),
    ('#', "progress-bar"),
    ('N', "no-buffer"),
    ('S', "show-error"),
    ('f', "fail"),
    ('g', "globoff"),
    ('i', "include"),
    ('o', "output"),
    ('s', "silent"),
    ('v', "verbose"),
    ('w', "write-out"),
];
/// The other short options with a value.
const SHORT_WITH_VALUE: &str = "CDEKPQUYcrtxyz";
/// The options that change only the output of cURL. The result of Kogu contains everything,
/// so the user needs no note.
const OUTPUT: &[&str] = &[
    "fail",
    "fail-with-body",
    "globoff",
    "include",
    "no-buffer",
    "no-progress-meter",
    "output",
    "progress-bar",
    "show-error",
    "show-headers",
    "silent",
    "verbose",
    "write-out",
];
/// The long options with a value that Kogu does not use. Without the list, the value would
/// look like the URL.
const WITH_VALUE: &[&str] = &[
    "aws-sigv4",
    "cacert",
    "capath",
    "cert",
    "cert-type",
    "ciphers",
    "config",
    "connect-timeout",
    "connect-to",
    "continue-at",
    "cookie-jar",
    "curves",
    "dns-servers",
    "doh-url",
    "dump-header",
    "expect100-timeout",
    "form",
    "form-string",
    "ftp-port",
    "interface",
    "keepalive-time",
    "key",
    "key-type",
    "limit-rate",
    "local-port",
    "max-filesize",
    "max-redirs",
    "netrc-file",
    "noproxy",
    "output",
    "output-dir",
    "pass",
    "pinnedpubkey",
    "preproxy",
    "proto",
    "proto-default",
    "proto-redir",
    "proxy",
    "proxy-header",
    "proxy-user",
    "quote",
    "range",
    "request-target",
    "resolve",
    "retry",
    "retry-delay",
    "retry-max-time",
    "socks4",
    "socks4a",
    "socks5",
    "socks5-hostname",
    "speed-limit",
    "speed-time",
    "stderr",
    "telnet-option",
    "time-cond",
    "tls-max",
    "tls13-ciphers",
    "trace",
    "trace-ascii",
    "unix-socket",
    "variable",
    "write-out",
];

/// A cURL command.
#[derive(Default)]
struct Command {
    url: Option<String>,
    method: Option<String>,
    headers: Vec<(String, String)>,
    user: Option<String>,
    token: Option<String>,
    /// The parts of the body. cURL joins them with `&`.
    data: Vec<String>,
    query: Vec<String>,
    is_json: bool,
    has_file: bool,
    is_upload: bool,
    is_get: bool,
    is_head: bool,
    follows: bool,
    is_insecure: bool,
    limit: Option<i64>,
    ignored: Vec<String>,
}

/// A command as the input of the tool, and a description without a secret.
#[derive(Debug)]
pub struct Import {
    /// The input for the mode of the request.
    pub input: Input,
    /// The method and the host, such as `POST api.example.com`.
    pub description: String,
}

/// Reads a cURL command. Returns `None` if the text is not a complete command.
pub fn import(text: &str) -> Option<Import> {
    let text = text.trim_start();
    let text = text.strip_prefix("$ ").unwrap_or(text);
    if !is_curl(text) {
        return None;
    }
    let words = shell::words(text)?;
    let mut command = Command::default();
    let mut rest = words.words.into_iter().skip(1);
    while let Some(word) = rest.next() {
        command.read(&word, &mut rest)?;
    }
    for variable in words.variables {
        command.ignored.push(format!("{variable} (a variable)"));
    }
    if words.has_more {
        command
            .ignored
            .push("the text after the command".to_owned());
    }
    command.into_import()
}

/// Returns whether a text starts with the name of the program.
pub fn is_curl(text: &str) -> bool {
    let text = text.strip_prefix("$ ").unwrap_or(text);
    text.strip_prefix("curl")
        .is_some_and(|rest| rest.starts_with([' ', '\t', '\\']))
}

impl Command {
    /// Reads one word, and the value after it. Returns `None` if the value is missing.
    fn read(&mut self, word: &str, rest: &mut impl Iterator<Item = String>) -> Option<()> {
        if let Some(name) = word.strip_prefix("--") {
            if !name.is_empty() {
                return self.option(name, None, rest);
            }
        } else if let Some(names) = word.strip_prefix('-').filter(|names| !names.is_empty()) {
            return self.short_options(names, rest);
        } else if self.url.is_none() {
            self.url = Some(word.to_owned());
        } else {
            self.ignored.push("a second URL".to_owned());
        }
        Some(())
    }

    /// Reads options such as `-sSLXPOST`.
    fn short_options(
        &mut self,
        names: &str,
        rest: &mut impl Iterator<Item = String>,
    ) -> Option<()> {
        for (index, letter) in names.char_indices() {
            let after = &names[index + letter.len_utf8()..];
            let long = SHORT.iter().find(|(short, _)| *short == letter);
            let has_value = match long {
                Some((_, name)) => takes_value(name),
                None => SHORT_WITH_VALUE.contains(letter),
            };
            let value = (has_value && !after.is_empty()).then(|| after.to_owned());
            match long {
                Some((_, name)) => self.option(name, value, rest)?,
                None => {
                    self.ignored.push(format!("-{letter}"));
                    if has_value && value.is_none() {
                        rest.next()?;
                    }
                }
            }
            if has_value {
                break;
            }
        }
        Some(())
    }

    fn option(
        &mut self,
        name: &str,
        value: Option<String>,
        rest: &mut impl Iterator<Item = String>,
    ) -> Option<()> {
        let value = if takes_value(name) {
            value.or_else(|| rest.next())?
        } else {
            String::new()
        };
        match name {
            "url" => self.url = Some(value),
            "request" => self.method = Some(value.to_ascii_uppercase()),
            "header" => self.header(&value),
            "user-agent" => self.headers.push(("User-Agent".to_owned(), value)),
            "referer" => self.headers.push(("Referer".to_owned(), value)),
            // A value without a `=` is the name of a file.
            "cookie" if value.contains('=') => self.headers.push(("Cookie".to_owned(), value)),
            "compressed" => {
                let methods = "gzip, deflate, br, zstd".to_owned();
                self.headers.push(("Accept-Encoding".to_owned(), methods));
            }
            "user" => self.user = Some(value),
            "oauth2-bearer" => self.token = Some(value),
            "data" | "data-ascii" | "data-binary" | "json" if value.starts_with('@') => {
                self.is_json |= name == "json";
                self.has_file = true;
            }
            "json" => {
                self.is_json = true;
                self.data.push(value);
            }
            // cURL removes the ends of the lines only from a file.
            "data" | "data-ascii" | "data-binary" | "data-raw" => self.data.push(value),
            "data-urlencode" => match encode(&value) {
                Some(value) => self.data.push(value),
                None => self.has_file = true,
            },
            "url-query" => match encode(&value) {
                Some(value) => self.query.push(value),
                None => self.ignored.push("--url-query".to_owned()),
            },
            "upload-file" => {
                self.has_file = true;
                self.is_upload = true;
            }
            "get" => self.is_get = true,
            "head" => self.is_head = true,
            "location" | "location-trusted" => self.follows = true,
            "insecure" => self.is_insecure = true,
            "max-time" => {
                let seconds: f64 = value.parse().ok()?;
                // The conversion limits a number that is out of range.
                self.limit = Some(seconds.ceil() as i64);
            }
            _ if OUTPUT.contains(&name) => {}
            _ => self.ignored.push(format!("--{name}")),
        }
        Some(())
    }

    fn header(&mut self, line: &str) {
        if line.starts_with('@') {
            self.ignored.push("--header with a file".to_owned());
        } else if let Some((name, value)) = line.split_once(':') {
            // cURL sends no header without a value.
            let value = value.trim();
            if !value.is_empty() && !name.eq_ignore_ascii_case("content-length") {
                self.headers
                    .push((name.trim().to_owned(), value.to_owned()));
            }
        } else if let Some(name) = line.strip_suffix(';') {
            self.headers.push((name.trim().to_owned(), String::new()));
        }
    }

    /// Removes a header, and returns its value.
    fn take_header(&mut self, name: &str) -> Option<String> {
        let is_same = |(found, _): &(String, String)| found.eq_ignore_ascii_case(name);
        let position = self.headers.iter().position(is_same)?;
        Some(self.headers.remove(position).1)
    }

    fn into_import(mut self) -> Option<Import> {
        let mut url = self.url.take()?;
        if !url.contains("://") {
            // A word in a sentence about cURL is not an address.
            if !url.contains(['.', ':']) && !url.starts_with("localhost") {
                return None;
            }
            url.insert_str(0, "http://");
        }
        let parsed = Url::parse(&url).ok()?;
        let host = parsed
            .host_str()
            .filter(|_| matches!(parsed.scheme(), "http" | "https"))?;
        if self.is_get {
            self.query.append(&mut self.data);
        }
        if !self.query.is_empty() {
            let (start, fragment) = url.split_once('#').unwrap_or((&url, ""));
            let separator = if start.contains('?') { '&' } else { '?' };
            let hash = if fragment.is_empty() { "" } else { "#" };
            url = format!("{start}{separator}{}{hash}{fragment}", self.query.join("&"));
        }

        let has_body = self.has_file || !self.data.is_empty();
        let default = match (self.is_head, self.is_upload, has_body) {
            (true, ..) => "HEAD",
            (_, true, _) => "PUT",
            (.., true) => "POST",
            _ => "GET",
        };
        let wanted = self.method.take();
        let wanted = wanted.as_deref().unwrap_or(default);
        let method = METHODS.iter().find(|method| method.id == wanted);
        if method.is_none() {
            self.ignored.push(format!("--request {wanted}"));
        }
        let method = method.map_or(default, |method| method.id);
        let description = format!("{method} {host}");

        let mut input = Input::new(REQUEST)
            .with_choice("method", method)
            .with("url", url)
            .with("follows_redirects", self.follows)
            .with("checks_certificate", !self.is_insecure);
        if let Some(limit) = self.limit.filter(|limit| *limit > 0) {
            input = input.with("timeout", limit.min(TIMEOUT_LIMIT));
        }
        input = self.add_user(input);
        input = self.add_body(input);
        let headers: Vec<_> = self
            .headers
            .drain(..)
            .map(|(name, value)| Pair::new(name, value))
            .collect();
        input = input.with("headers", headers);
        if !self.ignored.is_empty() {
            input = input.with("ignored", self.ignored.join(", "));
        }
        Some(Import { input, description })
    }

    /// Moves the identity of the user into the fields for secrets.
    fn add_user(&mut self, input: Input) -> Input {
        let basic = |input: Input, pair: &str| {
            let (user, password) = pair.split_once(':').unwrap_or((pair, ""));
            input
                .with_choice("authentication", "basic")
                .with("user", user)
                .with("password", password)
        };
        if let Some(user) = &self.user {
            return basic(input, user);
        }
        let mut token = self.token.take();
        if token.is_none()
            && let Some(value) = self.take_header("authorization")
        {
            let (scheme, rest) = value.split_once(' ').unwrap_or((&value, ""));
            match scheme.to_ascii_lowercase().as_str() {
                "bearer" => token = Some(rest.trim().to_owned()),
                "basic" => {
                    let bytes = data_encoding::BASE64.decode(rest.trim().as_bytes()).ok();
                    if let Some(pair) = bytes.and_then(|bytes| String::from_utf8(bytes).ok()) {
                        return basic(input, &pair);
                    }
                    self.headers.push(("Authorization".to_owned(), value));
                }
                _ => {
                    return input
                        .with_choice("authentication", "key")
                        .with("key_header", "Authorization")
                        .with("key", value);
                }
            }
        }
        if let Some(token) = token {
            return input
                .with_choice("authentication", "bearer")
                .with("token", token);
        }
        if let Some(key) = self.take_header(KEY_HEADER) {
            return input
                .with_choice("authentication", "key")
                .with("key_header", KEY_HEADER)
                .with("key", key);
        }
        input
    }

    fn add_body(&mut self, input: Input) -> Input {
        const CONTENT_TYPE: &str = "content-type";
        if self.has_file {
            // The user chooses the file, because the folder of the command is unknown.
            return input.with_choice("body_kind", "file");
        }
        if self.data.is_empty() {
            return input;
        }
        let separator = if self.is_json { "" } else { "&" };
        let data = self.data.join(separator);
        let media_type = self.take_header(CONTENT_TYPE);
        let has_accept = |(name, _): &(String, String)| name.eq_ignore_ascii_case("accept");
        if self.is_json && !self.headers.iter().any(has_accept) {
            // cURL adds the header for `--json`.
            self.headers
                .push(("Accept".to_owned(), "application/json".to_owned()));
        }
        let is_type = |name: &str| {
            media_type
                .as_deref()
                .is_some_and(|found| found.eq_ignore_ascii_case(name))
        };
        if is_type("application/json") || self.is_json && media_type.is_none() {
            return input.with_choice("body_kind", "json").with("body", data);
        }
        const FORM: &str = "application/x-www-form-urlencoded";
        if media_type.is_none() || is_type(FORM) {
            let pairs: Vec<_> = url::form_urlencoded::parse(data.as_bytes())
                .map(|(name, value)| (name.into_owned(), value.into_owned()))
                .collect();
            // Only an equal text shows that the rows contain the complete body.
            let has_names = pairs.iter().all(|(name, _)| !name.trim().is_empty());
            if has_names && super::request::form(&pairs) == data {
                let pairs: Vec<_> = pairs
                    .into_iter()
                    .map(|(name, value)| Pair::new(name, value))
                    .collect();
                return input
                    .with_choice("body_kind", "form")
                    .with("form", Value::Pairs(pairs));
            }
        }
        let media_type = media_type.unwrap_or_else(|| FORM.to_owned());
        self.headers.push(("Content-Type".to_owned(), media_type));
        input.with_choice("body_kind", "text").with("body", data)
    }
}

fn takes_value(name: &str) -> bool {
    const USED: &[&str] = &[
        "cookie",
        "data",
        "data-ascii",
        "data-binary",
        "data-raw",
        "data-urlencode",
        "header",
        "json",
        "max-time",
        "oauth2-bearer",
        "referer",
        "request",
        "upload-file",
        "url",
        "url-query",
        "user",
        "user-agent",
    ];
    USED.contains(&name) || WITH_VALUE.contains(&name)
}

/// Encodes the value of `--data-urlencode`: `text`, `=text`, or `name=text`. Returns `None`
/// for the name of a file.
fn encode(value: &str) -> Option<String> {
    let encode = |text: &str| -> String {
        // cURL uses `%20` for a space.
        let encoded: String = url::form_urlencoded::byte_serialize(text.as_bytes()).collect();
        encoded.replace('+', "%20")
    };
    match value.split_once('=') {
        Some(("", text)) => Some(encode(text)),
        Some((name, text)) if !name.contains('@') => Some(format!("{name}={}", encode(text))),
        _ if value.contains('@') => None,
        _ => Some(encode(value)),
    }
}
