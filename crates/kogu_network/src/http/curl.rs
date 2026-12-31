//! The cURL commands that the user pastes.

use kogu_tool::{Input, Pair, Value};
use url::Url;

use super::{
    COMPRESSION, METHODS, REQUEST, TIMEOUT_LIMIT, UNSUPPORTED, UNUSED, options, request::KEY_HEADER,
};
use crate::shell;

const CONTENT_TYPE: &str = "Content-Type";

/// A cURL command.
#[derive(Default)]
struct Command {
    /// The words that are not options, and whether the word before each of them is an
    /// option that Kogu does not know.
    addresses: Vec<(String, bool)>,
    method: Option<String>,
    headers: Vec<(String, String)>,
    /// The names of the headers that cURL must not send, and the options as the user wrote
    /// them.
    removed: Vec<(String, String)>,
    user_agent: Option<String>,
    referer: Option<String>,
    cookies: Vec<String>,
    is_compressed: bool,
    user: Option<String>,
    token: Option<String>,
    /// The body without the content of files.
    data: Option<String>,
    query: Vec<String>,
    is_json: bool,
    /// Whether a part of the body is in a file.
    has_file: bool,
    is_upload: bool,
    is_form: bool,
    is_get: bool,
    is_head: bool,
    follows: bool,
    is_insecure: bool,
    is_literal: bool,
    limit: Option<i64>,
    /// The parts that change the request, and that the fields cannot contain.
    unsupported: Vec<String>,
    /// The parts that do not change the request.
    unused: Vec<String>,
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
    let mut is_after_unknown = false;
    while let Some(word) = rest.next() {
        if matches!(word.as_str(), "--next" | "-:") {
            add(
                &mut command.unsupported,
                format!("{word} and the text after it"),
            );
            break;
        }
        is_after_unknown = command.read(&word, is_after_unknown, &mut rest)?;
    }
    for variable in words.variables {
        let kind = if variable.contains('…') {
            "a command"
        } else {
            "a variable"
        };
        add(&mut command.unsupported, format!("{variable} ({kind})"));
    }
    if words.has_more {
        // The text can contain the program that reads the answer, such as `| jq`.
        add(&mut command.unused, "the text after the command");
    }
    command.into_import()
}

/// Adds a part of the command to a list that contains each part once.
fn add(parts: &mut Vec<String>, part: impl Into<String>) {
    let part = part.into();
    if !parts.contains(&part) {
        parts.push(part);
    }
}

/// Returns whether a text starts with the name of the program.
pub fn is_curl(text: &str) -> bool {
    let text = text.strip_prefix("$ ").unwrap_or(text);
    text.strip_prefix("curl")
        .is_some_and(|rest| rest.starts_with([' ', '\t', '\\']))
}

impl Command {
    /// Reads one word, and the value after it. Returns `None` if the value is missing, and
    /// otherwise whether the word is an option that can have an unknown value.
    fn read(
        &mut self,
        word: &str,
        is_after_unknown: bool,
        rest: &mut impl Iterator<Item = String>,
    ) -> Option<bool> {
        if let Some(name) = word.strip_prefix("--") {
            if name.is_empty() {
                return Some(false);
            }
            if let Some((name, _)) = name.split_once('=') {
                // cURL accepts no value after a `=`. The value can be a secret.
                add(&mut self.unsupported, format!("--{name}"));
                return Some(false);
            }
            return self.option(name, &format!("--{name}"), None, rest);
        }
        if let Some(names) = word.strip_prefix('-').filter(|names| !names.is_empty()) {
            return self.short_options(names, rest);
        }
        self.addresses.push((word.to_owned(), is_after_unknown));
        Some(false)
    }

    /// Reads options such as `-sSLXPOST`.
    fn short_options(
        &mut self,
        names: &str,
        rest: &mut impl Iterator<Item = String>,
    ) -> Option<bool> {
        let mut is_unknown = false;
        for (index, letter) in names.char_indices() {
            let shown = format!("-{letter}");
            let Some(name) = options::long_name(letter) else {
                add(&mut self.unsupported, shown);
                is_unknown = true;
                continue;
            };
            let has_value = options::takes_value(name);
            let after = &names[index + letter.len_utf8()..];
            let value = (has_value && !after.is_empty()).then(|| after.to_owned());
            is_unknown = self.option(name, &shown, value, rest)?;
            if has_value {
                break;
            }
        }
        Some(is_unknown)
    }

    /// Reads an option. `shown` is the option as the user wrote it. The return value is the
    /// one of [`Command::read`].
    fn option(
        &mut self,
        name: &str,
        shown: &str,
        value: Option<String>,
        rest: &mut impl Iterator<Item = String>,
    ) -> Option<bool> {
        let has_value = options::takes_value(name);
        let value = if has_value {
            value.or_else(|| rest.next())?
        } else {
            String::new()
        };
        match name {
            "url" => self.addresses.push((value, false)),
            "request" => self.method = Some(value.to_ascii_uppercase()),
            "header" if value.starts_with('@') => self.add_file(shown, &value),
            "header" => self.header(shown, &value),
            "user-agent" => {
                if value.is_empty() {
                    let name = "User-Agent".to_owned();
                    self.removed.push((name, shown.to_owned()));
                }
                self.user_agent = Some(value);
            }
            "referer" => {
                // The end tells cURL to write the header after a redirect.
                let value = value.strip_suffix(";auto").unwrap_or(&value);
                self.referer = Some(value.to_owned());
            }
            "cookie" if value.contains('=') => self.cookies.push(value),
            "cookie" => self.add_file(shown, &value),
            "compressed" => self.is_compressed = true,
            "user" => self.user = Some(value),
            "oauth2-bearer" => self.token = Some(value),
            "data" | "data-ascii" | "data-binary" | "json" if value.starts_with('@') => {
                self.is_json |= name == "json";
                self.has_file = true;
                self.add_file(shown, &value);
            }
            "json" => {
                self.is_json = true;
                self.data.get_or_insert_default().push_str(&value);
            }
            // cURL removes the ends of the lines only from a file.
            "data" | "data-ascii" | "data-binary" | "data-raw" => self.add_data(&value),
            "data-urlencode" => match encode(&value) {
                Some(value) => self.add_data(&value),
                None => {
                    self.has_file = true;
                    self.add_file(shown, &value);
                }
            },
            "url-query" => match value.strip_prefix('+') {
                Some(value) => self.query.push(value.to_owned()),
                None => match encode(&value) {
                    Some(value) => self.query.push(value),
                    None => self.add_file(shown, &value),
                },
            },
            "upload-file" => {
                self.has_file = true;
                self.is_upload = true;
                self.add_file(shown, &value);
            }
            "form" | "form-string" => {
                self.is_form = true;
                add(&mut self.unsupported, shown);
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
            _ if options::is_without_effect(name) => {
                self.is_literal |= name == "globoff";
                add(&mut self.unused, shown);
            }
            _ => {
                add(&mut self.unsupported, shown);
                return Some(!has_value);
            }
        }
        Some(false)
    }

    /// Adds an option with the name of a file. Kogu does not know the folder of the command.
    fn add_file(&mut self, shown: &str, value: &str) {
        add(&mut self.unsupported, format!("{shown} {value}"));
    }

    /// Adds a part of the body. cURL writes a `&` between two parts.
    fn add_data(&mut self, value: &str) {
        match &mut self.data {
            Some(data) => {
                data.push('&');
                data.push_str(value);
            }
            None => self.data = Some(value.to_owned()),
        }
    }

    fn header(&mut self, shown: &str, line: &str) {
        if let Some((name, value)) = line.split_once(':') {
            let (name, value) = (name.trim(), value.trim());
            if value.is_empty() {
                // cURL then sends no header with the name, and also not its own one.
                self.removed
                    .push((name.to_owned(), format!("{shown} {name}:")));
            } else if !name.eq_ignore_ascii_case("content-length") {
                self.headers.push((name.to_owned(), value.to_owned()));
            }
        } else if let Some(name) = line.strip_suffix(';') {
            self.headers.push((name.trim().to_owned(), String::new()));
        }
    }

    /// Records the removed headers that Kogu would send. `has_body` and `has_user` tell
    /// whether the request has a body, and whether the URL contains a name or a password.
    fn add_removed(&mut self, has_body: bool, has_user: bool) {
        for (name, shown) in std::mem::take(&mut self.removed) {
            let is_sent = match name.to_ascii_lowercase().as_str() {
                "accept" | "host" | "user-agent" => true,
                "content-type" | "content-length" => has_body,
                "authorization" => has_user || self.user.is_some() || self.token.is_some(),
                "cookie" => !self.cookies.is_empty(),
                "referer" => self.referer.as_ref().is_some_and(|text| !text.is_empty()),
                "accept-encoding" => self.is_compressed,
                _ => false,
            };
            // cURL still sends a header of the user with a value.
            if is_sent && !self.has_header(&name) {
                add(
                    &mut self.unsupported,
                    format!("{shown} (removes the header)"),
                );
            }
        }
    }

    /// Removes a header, and returns its value.
    fn take_header(&mut self, name: &str) -> Option<String> {
        let is_same = |(found, _): &(String, String)| found.eq_ignore_ascii_case(name);
        let position = self.headers.iter().position(is_same)?;
        Some(self.headers.remove(position).1)
    }

    /// Returns the URL. A second URL and a pattern in the URL are parts without a field.
    fn take_url(&mut self) -> Option<String> {
        let mut addresses = std::mem::take(&mut self.addresses);
        if addresses.len() > 1 {
            let is_address = |(text, is_after_unknown): &(String, bool)| {
                !is_after_unknown || text.contains("://")
            };
            if addresses.iter().any(is_address) {
                addresses.retain(is_address);
            }
        }
        let mut addresses = addresses.into_iter().map(|(text, _)| text);
        let url = addresses.next()?;
        if addresses.next().is_some() {
            add(&mut self.unsupported, "a second URL");
        }
        if !self.is_literal
            && let Some(pattern) = pattern(&url)
        {
            add(
                &mut self.unsupported,
                format!("the pattern {pattern} of the URL"),
            );
        }
        Some(url)
    }

    /// Adds the headers that cURL writes for its options. A header of the user replaces them.
    fn add_headers(&mut self) {
        let cookies = std::mem::take(&mut self.cookies);
        let cookies = (!cookies.is_empty()).then(|| cookies.join("; "));
        let methods = self.is_compressed.then(|| COMPRESSION.to_owned());
        let headers = [
            ("User-Agent", self.user_agent.take()),
            ("Referer", self.referer.take()),
            ("Cookie", cookies),
            ("Accept-Encoding", methods),
        ];
        for (name, value) in headers {
            // cURL writes no header for an empty value.
            if let Some(value) = value.filter(|value| !value.is_empty())
                && !self.has_header(name)
            {
                self.headers.push((name.to_owned(), value));
            }
        }
    }

    fn has_header(&self, name: &str) -> bool {
        let mut names = self.headers.iter().map(|(name, _)| name);
        names.any(|found| found.eq_ignore_ascii_case(name))
    }

    fn into_import(mut self) -> Option<Import> {
        let mut url = self.take_url()?;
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
            // cURL also adds the content of the files to the URL, except for an upload.
            self.query.extend(self.data.take());
            self.has_file = self.is_upload;
        }
        if !self.query.is_empty() {
            let (start, fragment) = url.split_once('#').unwrap_or((&url, ""));
            let separator = if start.contains('?') { '&' } else { '?' };
            let hash = if fragment.is_empty() { "" } else { "#" };
            url = format!("{start}{separator}{}{hash}{fragment}", self.query.join("&"));
        }

        let has_body = self.has_file || self.is_form || self.data.is_some();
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
            add(&mut self.unsupported, format!("--request {wanted}"));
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
        let has_user = !parsed.username().is_empty() || parsed.password().is_some();
        let is_type = |(name, _): &(String, String)| name.eq_ignore_ascii_case(CONTENT_TYPE);
        let removes_type = self.removed.iter().any(is_type);
        self.add_removed(has_body, has_user);
        self.add_headers();
        input = self.add_user(input, has_user);
        input = self.add_body(input, removes_type);
        let headers: Vec<_> = self
            .headers
            .drain(..)
            .map(|(name, value)| Pair::new(name, value))
            .collect();
        input = input.with("headers", headers);
        if !self.unsupported.is_empty() {
            input = input.with(UNSUPPORTED, self.unsupported.join("\n"));
        }
        if !self.unused.is_empty() {
            input = input.with(UNUSED, self.unused.join(", "));
        }
        Some(Import { input, description })
    }

    /// Moves the identity of the user into the fields for secrets. `has_user` tells whether
    /// the URL contains a name or a password.
    fn add_user(&mut self, input: Input, has_user: bool) -> Input {
        let basic = |input: Input, pair: &str| {
            let (user, password) = pair.split_once(':').unwrap_or((pair, ""));
            input
                .with_choice("authentication", "basic")
                .with("user", user)
                .with("password", password)
        };
        let bearer = |input: Input, token: &str| {
            input
                .with_choice("authentication", "bearer")
                .with("token", token)
        };
        // cURL prefers the header to `--oauth2-bearer`, and the token to `--user`.
        if let Some(value) = self.take_header("authorization") {
            let (scheme, rest) = value.split_once(' ').unwrap_or((&value, ""));
            match scheme.to_ascii_lowercase().as_str() {
                "bearer" => return bearer(input, rest.trim()),
                "basic" => {
                    let bytes = data_encoding::BASE64.decode(rest.trim().as_bytes()).ok();
                    if let Some(pair) = bytes.and_then(|bytes| String::from_utf8(bytes).ok()) {
                        return basic(input, &pair);
                    }
                }
                _ => {}
            }
            return input
                .with_choice("authentication", "key")
                .with("key_header", "Authorization")
                .with("key", value);
        }
        if let Some(token) = self.token.take() {
            return bearer(input, &token);
        }
        if let Some(user) = self.user.take() {
            return basic(input, &user);
        }
        if !has_user && let Some(key) = self.take_header(KEY_HEADER) {
            return input
                .with_choice("authentication", "key")
                .with("key_header", KEY_HEADER)
                .with("key", key);
        }
        input
    }

    /// Moves the body into the fields, and adds the headers that describe the body.
    /// `removes_type` tells whether the user removes the header with the type.
    fn add_body(&mut self, input: Input, removes_type: bool) -> Input {
        const FORM: &str = "application/x-www-form-urlencoded";
        const JSON: &str = "application/json";
        if self.is_json && !self.has_header("accept") {
            // cURL adds the header for `--json`.
            self.headers.push(("Accept".to_owned(), JSON.to_owned()));
        }
        let Some(data) = self.data.take() else {
            if !self.has_file {
                // With `-G`, cURL moves the JSON into the URL and still sends its type.
                if self.is_json && !removes_type && !self.has_header(CONTENT_TYPE) {
                    self.headers
                        .push((CONTENT_TYPE.to_owned(), JSON.to_owned()));
                }
                return input;
            }
            // cURL writes the same type for all files. An upload has no type.
            if !self.is_upload && !self.has_header(CONTENT_TYPE) {
                let media_type = if self.is_json { JSON } else { FORM };
                self.headers
                    .push((CONTENT_TYPE.to_owned(), media_type.to_owned()));
            }
            return input.with_choice("body_kind", "file");
        };
        let media_type = self.take_header(CONTENT_TYPE);
        let is_type = |name: &str| {
            media_type
                .as_deref()
                .is_some_and(|found| found.eq_ignore_ascii_case(name))
        };
        if is_type(JSON) || self.is_json && media_type.is_none() {
            return input.with_choice("body_kind", "json").with("body", data);
        }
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
        self.headers.push((CONTENT_TYPE.to_owned(), media_type));
        input.with_choice("body_kind", "text").with("body", data)
    }
}

/// Returns the first pattern of a URL that cURL replaces: `{a,b}`, `[1-9]`, or `[a-z]`.
fn pattern(url: &str) -> Option<&str> {
    let mut index = 0;
    while let Some(offset) = url[index..].find(['{', '[']) {
        let start = index + offset;
        let is_list = url[start..].starts_with('{');
        let end = start + url[start..].find(if is_list { '}' } else { ']' })?;
        let is_pattern = if is_list {
            // A shell replaces `${NAME}` before cURL reads the URL.
            !url[..start].ends_with('$')
        } else {
            // An address of IPv6 and the name of a parameter also have brackets.
            is_range(&url[start + 1..end])
        };
        if is_pattern {
            return Some(&url[start..=end]);
        }
        index = end + 1;
    }
    None
}

/// Returns whether a text is a range such as `1-9`, `a-z`, or `0-100:10`.
fn is_range(text: &str) -> bool {
    let range = text.split_once(':').map_or(text, |(range, _)| range);
    range.split_once('-').is_some_and(|(first, last)| {
        let is_number = |text: &str| !text.is_empty() && text.bytes().all(|c| c.is_ascii_digit());
        let is_letter = |text: &str| text.len() == 1 && text.as_bytes()[0].is_ascii_alphabetic();
        is_number(first) && is_number(last) || is_letter(first) && is_letter(last)
    })
}

/// Encodes the value of `--data-urlencode`: `text`, `=text`, or `name=text`. Returns `None`
/// for the name of a file: `@file` or `name@file`.
fn encode(value: &str) -> Option<String> {
    let encode =
        |text: &str| -> String { url::form_urlencoded::byte_serialize(text.as_bytes()).collect() };
    // cURL looks for the `=` first, so the name can contain a `@`.
    match value.split_once('=') {
        Some(("", text)) => Some(encode(text)),
        Some((name, text)) => Some(format!("{name}={}", encode(text))),
        None if value.contains('@') => None,
        None => Some(encode(value)),
    }
}
