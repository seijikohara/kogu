//! The request in the fields of the tool.

use std::{borrow::Cow, fmt, path::PathBuf, time::Duration};

use hyper::header::{HeaderName, HeaderValue};
use kogu_tool::{Content, Input, Problem};
use url::Url;

use crate::address;

/// The longest body of a request, in bytes. The app keeps the body in the memory.
const BODY_LIMIT: u64 = 100_000_000;
/// The header of an API key without another name.
pub const KEY_HEADER: &str = "X-API-Key";
/// The parts of the names of headers that usually contain a secret.
const SECRET_NAMES: &[&str] = &[
    "api-key",
    "apikey",
    "authentication",
    "authorization",
    "cookie",
    "credential",
    "passwd",
    "password",
    "secret",
    "session",
    "signature",
    "token",
];
/// The complete words in the names of headers with a secret. As parts, the words would also
/// match `Author` and `Keyboard`.
const SECRET_WORDS: &[&str] = &["auth", "key"];
/// The headers with a secret word that contain no secret.
const PUBLIC_NAMES: &[&str] = &[
    "idempotency-key",
    "sec-websocket-accept",
    "sec-websocket-key",
];
/// The schemes with and without encryption.
const SCHEMES: [&str; 2] = ["https", "http"];
const USER_AGENT: &str = concat!("Kogu/", env!("CARGO_PKG_VERSION"));
const FORM: &str = "application/x-www-form-urlencoded";
const JSON: &str = "application/json";
const TEXT: &str = "text/plain; charset=utf-8";

/// How the user proves the identity to the server.
#[derive(Clone, PartialEq, Eq)]
pub enum Authentication {
    /// Nothing.
    None,
    /// A token in the header `Authorization`.
    Bearer(String),
    /// A name and a password in the header `Authorization`.
    Basic {
        /// The name of the user.
        user: String,
        /// The password.
        password: String,
    },
    /// A key in a header.
    Key {
        /// The name of the header.
        header: String,
        /// The key.
        key: String,
    },
}

/// The value is a secret, so the output contains only the type.
impl fmt::Debug for Authentication {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::None => "None",
            Self::Bearer(_) => "Bearer",
            Self::Basic { .. } => "Basic",
            Self::Key { .. } => "Key",
        })
    }
}

/// The body of a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Body {
    /// No body.
    None,
    /// The names and the values of a form.
    Form(Vec<(String, String)>),
    /// A text, and its media type.
    Text(String, &'static str),
    /// A file, and its media type.
    File(PathBuf, String),
}

impl Body {
    /// Returns the value of the header `Content-Type`.
    pub fn media_type(&self) -> Option<&str> {
        match self {
            Self::None => None,
            Self::Form(_) => Some(FORM),
            Self::Text(_, media_type) => Some(media_type),
            Self::File(_, media_type) => Some(media_type),
        }
    }

    /// Returns the bytes. The function reads the file.
    ///
    /// # Errors
    ///
    /// Returns a problem if the file is too long or not readable.
    pub fn bytes(&self) -> Result<Vec<u8>, Problem> {
        match self {
            Self::None => Ok(Vec::new()),
            Self::Form(pairs) => Ok(form(pairs).into_bytes()),
            Self::Text(text, _) => Ok(text.clone().into_bytes()),
            Self::File(path, _) => Ok(Content::File(path).bytes(BODY_LIMIT)?.into_owned()),
        }
    }
}

/// Encodes the names and the values of a form.
pub fn form(pairs: &[(String, String)]) -> String {
    let mut encoder = url::form_urlencoded::Serializer::new(String::new());
    encoder.extend_pairs(pairs);
    encoder.finish()
}

/// A request before Kogu sends it.
#[derive(Clone, Debug)]
pub struct Request {
    /// The method, such as `GET`.
    pub method: &'static str,
    /// The address, without a name and a password.
    pub url: Url,
    /// The headers of the user.
    pub headers: Vec<(String, String)>,
    /// The identity of the user.
    pub authentication: Authentication,
    /// The body.
    pub body: Body,
    /// Whether Kogu follows the redirects of the server.
    pub follows_redirects: bool,
    /// Whether macOS checks the certificate of the server.
    pub checks_certificate: bool,
    /// The time limit for the complete request.
    pub timeout: Duration,
}

impl Request {
    /// Reads the fields.
    ///
    /// # Errors
    ///
    /// Returns a problem for a wrong URL or for a wrong header.
    pub fn read(input: &Input) -> Result<Self, Problem> {
        let mut url = address::read(input.text("url"), SCHEMES)?;
        let user = address::take_user(&mut url);
        let mut authentication = match input.choice("authentication") {
            "bearer" => Authentication::Bearer(input.text("token").trim().to_owned()),
            "basic" => Authentication::Basic {
                user: input.text("user").to_owned(),
                password: input.text("password").to_owned(),
            },
            "key" => Authentication::Key {
                header: input.text("key_header").trim().to_owned(),
                key: input.text("key").trim().to_owned(),
            },
            _ => Authentication::None,
        };
        if authentication == Authentication::None
            && let Some((user, password)) = user
        {
            authentication = Authentication::Basic { user, password };
        }
        url.set_fragment(None);

        let headers = input.pairs("headers");
        let headers: Vec<_> = headers
            .map(|(name, value)| (name.to_owned(), value.trim().to_owned()))
            .collect();
        for (name, value) in &headers {
            header(name, value).map_err(|problem| problem.in_field("headers"))?;
        }
        if let Some((name, value)) = authorization(&authentication) {
            let field = match authentication {
                Authentication::Bearer(_) => "token",
                Authentication::Key { .. } if header(&name, "").is_err() => "key_header",
                Authentication::Key { .. } => "key",
                _ => "password",
            };
            header(&name, &value).map_err(|problem| problem.in_field(field))?;
        }
        Ok(Self {
            method: input.choice("method"),
            url,
            headers,
            authentication,
            body: read_body(input),
            follows_redirects: input.is_on("follows_redirects"),
            checks_certificate: input.is_on("checks_certificate"),
            timeout: Duration::from_secs(input.number("timeout").unsigned_abs()),
        })
    }

    /// Returns whether the user wrote a header.
    pub fn has_header(&self, name: &str) -> bool {
        let mut names = self.headers.iter().map(|(name, _)| name);
        names.any(|found| found.eq_ignore_ascii_case(name))
    }

    /// Returns the media type of the body, unless the user wrote the header.
    pub fn media_type(&self) -> Option<&str> {
        let media_type = self.body.media_type()?;
        (!self.has_header("content-type")).then_some(media_type)
    }

    /// Returns all headers of the request except the ones for the connection.
    ///
    /// # Errors
    ///
    /// Returns a problem if a header contains a character that HTTP does not permit.
    pub fn all_headers(&self) -> Result<Vec<(HeaderName, HeaderValue)>, Problem> {
        let mut headers = Vec::with_capacity(self.headers.len() + 4);
        for (name, value) in &self.headers {
            headers.push(header(name, value)?);
        }
        if let Some((name, value)) = authorization(&self.authentication) {
            headers.push(header(&name, &value)?);
        }
        if let Some(media_type) = self.media_type() {
            headers.push(header("content-type", media_type)?);
        }
        for (name, value) in [("user-agent", USER_AGENT), ("accept", "*/*")] {
            if !self.has_header(name) {
                headers.push(header(name, value)?);
            }
        }
        Ok(headers)
    }

    /// Returns whether a result must not contain the value of a header.
    pub fn is_secret(&self, name: &str) -> bool {
        let is_key = matches!(&self.authentication, Authentication::Key { header, .. }
            if header.eq_ignore_ascii_case(name));
        is_key || is_secret_header(name)
    }

    /// Returns the names of the headers with a secret.
    pub fn secret_names(&self) -> Vec<&str> {
        let mut names = Vec::new();
        match &self.authentication {
            Authentication::None => {}
            Authentication::Bearer(_) | Authentication::Basic { .. } => names.push("Authorization"),
            Authentication::Key { header, .. } if header.is_empty() => names.push(KEY_HEADER),
            Authentication::Key { header, .. } => names.push(header),
        }
        for (name, _) in &self.headers {
            let is_new = !names.iter().any(|found| found.eq_ignore_ascii_case(name));
            if is_new && self.is_secret(name) {
                names.push(name);
            }
        }
        names
    }

    /// Prepares the request for another server after a redirect. The server must not receive
    /// the values that prove the identity of the user, and it has another name.
    pub fn change_server(&mut self) {
        let headers = std::mem::take(&mut self.headers);
        self.headers = headers
            .into_iter()
            .filter(|(name, _)| !self.is_secret(name) && !name.eq_ignore_ascii_case("host"))
            .collect();
        self.authentication = Authentication::None;
    }
}

/// Returns whether a header usually contains a secret.
pub fn is_secret_header(name: &str) -> bool {
    let name = name.to_ascii_lowercase().replace('_', "-");
    let has_part = SECRET_NAMES.iter().any(|part| name.contains(part))
        || name.split('-').any(|word| SECRET_WORDS.contains(&word));
    has_part && !PUBLIC_NAMES.contains(&name.as_str())
}

/// Returns the header for the identity of the user.
fn authorization(authentication: &Authentication) -> Option<(Cow<'_, str>, Cow<'_, str>)> {
    match authentication {
        Authentication::None => None,
        Authentication::Bearer(token) => {
            Some(("authorization".into(), format!("Bearer {token}").into()))
        }
        Authentication::Basic { user, password } => {
            Some(("authorization".into(), basic(user, password).into()))
        }
        Authentication::Key { header, key } => {
            let header = if header.is_empty() {
                KEY_HEADER
            } else {
                header
            };
            Some((header.into(), key.into()))
        }
    }
}

/// Returns the value of the header `Authorization` for a name and a password.
pub fn basic(user: &str, password: &str) -> String {
    let value = data_encoding::BASE64.encode(format!("{user}:{password}").as_bytes());
    format!("Basic {value}")
}

/// Creates a header. The problem contains only the name, because the value can be a secret.
///
/// # Errors
///
/// Returns a problem if HTTP does not permit a character.
pub fn header(name: &str, value: &str) -> Result<(HeaderName, HeaderValue), Problem> {
    let found = HeaderName::from_bytes(name.as_bytes()).map_err(|_| {
        Problem::new(format!("\"{name}\" is not a name of a header."))
            .hint("Use only letters, digits, and hyphens.")
    })?;
    let mut value = HeaderValue::from_bytes(value.as_bytes()).map_err(|_| {
        Problem::new(format!(
            "The value of the header {name} contains a control character."
        ))
        .hint("Remove line breaks and other control characters.")
    })?;
    value.set_sensitive(is_secret_header(name));
    Ok((found, value))
}

fn read_body(input: &Input) -> Body {
    let text = |media_type: &'static str| match input.content("body") {
        Content::Text(text) => Body::Text(text.to_owned(), media_type),
        Content::File(path) => Body::File(path.to_owned(), media_type.to_owned()),
    };
    match input.choice("body_kind") {
        "json" => text(JSON),
        "text" => text(TEXT),
        "form" => {
            let pairs = input.pairs("form");
            Body::Form(
                pairs
                    .map(|(name, value)| (name.to_owned(), value.to_owned()))
                    .collect(),
            )
        }
        "file" => match input.paths("file") {
            [path, ..] => {
                let media_type = mime_guess::from_path(path).first_or_octet_stream();
                Body::File(path.clone(), media_type.to_string())
            }
            [] => Body::None,
        },
        _ => Body::None,
    }
}
