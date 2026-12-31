//! Reads the key for a signature.

use std::fmt;

use kogu_tool::{Problem, format};
use serde_json::{Map, Value};
use x509_parser::prelude::{FromDer as _, X509Certificate};

use super::{BASE64, BASE64_URL, DETECT, public};
use crate::{
    bytes,
    keys::{Curve, PrivateKey, PublicKey, RsaNumbers},
    pem,
};

/// A key, or a secret that the sender and the receiver share.
pub enum Key {
    Secret(Vec<u8>),
    Public(PublicKey),
    Private(PrivateKey),
}

/// The output contains only the length of a secret, and the type of a key.
impl fmt::Debug for Key {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Secret(secret) => {
                write!(formatter, "Secret({})", format::count(secret.len(), "byte"))
            }
            Self::Public(key) => write!(formatter, "Public({})", key.kind()),
            Self::Private(key) => write!(formatter, "Private({})", key.public().kind()),
        }
    }
}

impl Key {
    /// Returns the key that checks a signature, or `None` for a secret.
    pub fn public(&self) -> Option<PublicKey> {
        match self {
            Self::Secret(_) => None,
            Self::Public(key) => Some(key.clone()),
            Self::Private(key) => Some(key.public()),
        }
    }

    /// Returns the type, such as `a public key (Ed25519)`. The text contains no secret.
    pub fn describe(&self) -> String {
        match self {
            Self::Secret(_) => "a shared secret".to_owned(),
            Self::Public(key) => format!("a public key ({})", key.kind()),
            Self::Private(key) => format!("a private key ({})", key.public().kind()),
        }
    }
}

/// A key with the information of a JSON Web Key.
#[derive(Debug)]
pub struct Found {
    pub key: Key,
    /// The ID in a key set.
    pub id: Option<String>,
    /// The only method that may use the key.
    pub algorithm: Option<String>,
}

impl From<Key> for Found {
    fn from(key: Key) -> Self {
        Self {
            key,
            id: None,
            algorithm: None,
        }
    }
}

/// Reads one or more keys. The form applies only to a secret text. A public key never
/// becomes the secret of an HMAC, even without a frame of PEM or as Base64.
///
/// # Errors
///
/// Returns a problem if the text is a key that the tool cannot use.
pub fn read(text: &str, form: &str) -> Result<Vec<Found>, Problem> {
    let decoded = [bytes::from_base64(text), bytes::from_base64url(text)];
    let mut decoded = decoded.iter().flatten();
    let result = from_key_text(text)
        .or_else(|| decoded.find_map(|content| from_key_bytes(content)))
        .unwrap_or_else(|| from_secret(text, form));
    result.map_err(|problem| problem.in_field("key"))
}

/// Reads a text with a certain form of a key. `None` means that the text can be a secret.
fn from_key_text(text: &str) -> Option<Result<Vec<Found>, Problem>> {
    let text = text.trim_start_matches('\u{feff}').trim();
    if pem::start(text).is_some() || text.starts_with("-----BEGIN") {
        return Some(from_pem(text));
    }
    if let Some(keys) = json_web_keys(text) {
        return Some(from_json(&keys));
    }
    let keys = public::from_lines(text);
    (!keys.is_empty()).then(|| keys.into_iter().map(from_public).collect())
}

/// Reads the decoded form of a Base64 text. `None` means that the bytes can be a secret.
fn from_key_bytes(content: &[u8]) -> Option<Result<Vec<Found>, Problem>> {
    if let Some(key) = public::from_bytes(content) {
        return Some(from_public(key).map(|key| vec![key]));
    }
    from_key_text(std::str::from_utf8(content).ok()?)
}

fn from_public(key: public::Found) -> Result<Found, Problem> {
    let key = key.ok_or_else(unsupported)?;
    Ok(Key::Public(key).into())
}

fn from_secret(text: &str, form: &str) -> Result<Vec<Found>, Problem> {
    // An editor adds a line break at the end of a file.
    let text = text.strip_suffix('\n').unwrap_or(text);
    let text = text.strip_suffix('\r').unwrap_or(text);
    let base64 = bytes::from_base64(text);
    let url = bytes::from_base64url(text);
    let secrets = match form {
        BASE64 => vec![base64],
        BASE64_URL => vec![url],
        DETECT => vec![Some(text.as_bytes().to_vec()), base64, url],
        _ => vec![Some(text.as_bytes().to_vec())],
    };
    let secrets = secrets.into_iter().flatten();
    let keys: Vec<_> = secrets
        .filter(|secret| !secret.is_empty())
        .map(|secret| Key::Secret(secret).into())
        .collect();
    if keys.is_empty() {
        return Err(Problem::new("The secret is not correct Base64.")
            .hint("Select another form of the secret."));
    }
    Ok(keys)
}

fn from_pem(text: &str) -> Result<Vec<Found>, Problem> {
    let mut keys = Vec::new();
    for block in pem::blocks(text) {
        let Some(content) = &block.content else {
            return Err(damaged());
        };
        if block.label == "ENCRYPTED PRIVATE KEY" || block.has_headers {
            return Err(Problem::new("The private key has a passphrase.")
                .hint("Remove the passphrase with openssl pkey, and paste the new key."));
        }
        let key = match block.label {
            "PUBLIC KEY" => PublicKey::from_spki(content).map(Key::Public),
            "RSA PUBLIC KEY" => PublicKey::from_pkcs1(content).map(Key::Public),
            "CERTIFICATE" => X509Certificate::from_der(content)
                .ok()
                .and_then(|(_, certificate)| PublicKey::from_spki(certificate.public_key().raw))
                .map(Key::Public),
            "PRIVATE KEY" => PrivateKey::from_pkcs8(content).map(Key::Private),
            "RSA PRIVATE KEY" => PrivateKey::from_pkcs1(content).map(Key::Private),
            "EC PRIVATE KEY" => PrivateKey::from_sec1(content).map(Key::Private),
            // `openssl ecparam` writes the name of the curve before the key.
            "EC PARAMETERS" => continue,
            _ => None,
        };
        keys.push(key.ok_or_else(unsupported)?.into());
    }
    if keys.is_empty() {
        return Err(damaged());
    }
    Ok(keys)
}

fn damaged() -> Problem {
    Problem::new("The PEM key is not complete.")
        .hint("Copy the key with its BEGIN line and its END line.")
}

fn unsupported() -> Problem {
    Problem::new("The key is damaged, or it has a type that the tool cannot use.").hint(
        "Use an RSA key with 1024 to 8192 bits, a key for P-256, P-384, or P-521, or an Ed25519 key.",
    )
}

/// Returns the objects of a JSON Web Key, of a key set, or of a list of keys. `None` means
/// that the text is something else.
fn json_web_keys(text: &str) -> Option<Vec<Value>> {
    if !text.starts_with(['{', '[']) {
        return None;
    }
    let value: Value = serde_json::from_str(text).ok()?;
    if let Value::Array(keys) = value {
        return keys
            .iter()
            .any(|key| key.get("kty").is_some())
            .then_some(keys);
    }
    if let Some(keys) = value.get("keys") {
        return Some(keys.as_array().cloned().unwrap_or_default());
    }
    value.get("kty").is_some().then(|| vec![value])
}

fn from_json(keys: &[Value]) -> Result<Vec<Found>, Problem> {
    let found: Vec<_> = keys
        .iter()
        .filter_map(|value| {
            let value = value.as_object()?;
            let text = |name| value.get(name).and_then(Value::as_str).map(str::to_owned);
            Some(Found {
                key: from_object(value)?,
                id: text("kid"),
                algorithm: text("alg"),
            })
        })
        .collect();
    if found.is_empty() {
        return Err(
            Problem::new("The JSON Web Key contains no key that the tool can use.").hint(
                "Use an RSA key, a key for P-256, P-384, or P-521, an Ed25519 key, or a secret.",
            ),
        );
    }
    Ok(found)
}

/// Reads a key with the names of RFC 7518 and RFC 8037.
fn from_object(value: &Map<String, Value>) -> Option<Key> {
    let text = |name: &str| value.get(name)?.as_str();
    let bytes = |name: &str| bytes::from_base64url(text(name)?);
    let has_secret = value.contains_key("d");
    match text("kty")? {
        "oct" => bytes("k")
            .filter(|secret| !secret.is_empty())
            .map(Key::Secret),
        "RSA" if has_secret => {
            let numbers = RsaNumbers {
                modulus: &bytes("n")?,
                public_exponent: &bytes("e")?,
                private_exponent: &bytes("d")?,
                primes: [&bytes("p")?, &bytes("q")?],
            };
            PrivateKey::from_rsa_numbers(numbers).map(Key::Private)
        }
        "RSA" => PublicKey::from_rsa_numbers(&bytes("n")?, &bytes("e")?).map(Key::Public),
        "EC" => {
            let curves = [Curve::P256, Curve::P384, Curve::P521];
            let name = text("crv")?;
            let curve = curves.into_iter().find(|curve| curve.name() == name)?;
            if has_secret {
                return PrivateKey::from_scalar(curve, &bytes("d")?).map(Key::Private);
            }
            let (x, y) = (bytes("x")?, bytes("y")?);
            if x.len() != curve.length() || y.len() != curve.length() {
                return None;
            }
            // The first byte marks a point with both coordinates.
            let point = [&[4], &x[..], &y[..]].concat();
            PublicKey::from_point(curve, &point).map(Key::Public)
        }
        "OKP" if text("crv")? == "Ed25519" => {
            if has_secret {
                PrivateKey::from_ed25519(&bytes("d")?).map(Key::Private)
            } else {
                PublicKey::from_ed25519(&bytes("x")?).map(Key::Public)
            }
        }
        _ => None,
    }
}
