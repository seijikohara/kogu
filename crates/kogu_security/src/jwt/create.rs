//! Creates a token.

use kogu_tool::{Choice, Fact, Input, Language, Problem, Report, Text, Tone, format};
use serde_json::Value;

use super::{
    algorithm::{Algorithm, Method},
    json::Claims,
    key::{self, Key},
};
use crate::{
    clock::Clock,
    keys::{self, KeyKind, SHORTEST_RSA_KEY},
};

pub const ALGORITHMS: &[Choice] = &[
    Choice::new("HS256", "HS256"),
    Choice::new("HS384", "HS384"),
    Choice::new("HS512", "HS512"),
    Choice::new("RS256", "RS256"),
    Choice::new("RS384", "RS384"),
    Choice::new("RS512", "RS512"),
    Choice::new("PS256", "PS256"),
    Choice::new("ES256", "ES256"),
    Choice::new("ES384", "ES384"),
    Choice::new("EdDSA", "EdDSA"),
];

const HOUR: i64 = 3600;
const DAY: i64 = 24 * HOUR;

/// Creates a token from the claims, the method, and the key of the form.
///
/// # Errors
///
/// Returns a problem if the claims are not a JSON object, or if the key does not fit the
/// method.
pub fn create(input: &Input, clock: &Clock) -> Result<Report, Problem> {
    let claims = Claims::read(input.text("source"))?;
    let algorithm = Algorithm::from_id(input.choice("algorithm"))
        .ok_or_else(|| Problem::new("The algorithm is not available.").in_field("algorithm"))?;
    let lifetime = match input.choice("expires") {
        "hour" => Some(HOUR),
        "day" => Some(DAY),
        "month" => Some(30 * DAY),
        _ => None,
    };
    let now = clock.second();
    let numbers = lifetime.map(|lifetime| [("iat", now), ("exp", now.saturating_add(lifetime))]);
    let payload = claims.with_numbers(numbers.as_ref().map_or(&[], |numbers| numbers));

    let id = input.text("key_id").trim();
    let id = if id.is_empty() {
        String::new()
    } else {
        format!(",\"kid\":{}", Value::from(id))
    };
    let header = format!("{{\"alg\":\"{}\",\"typ\":\"JWT\"{id}}}", algorithm.id);
    let encode = |bytes: &[u8]| data_encoding::BASE64URL_NOPAD.encode(bytes);
    let signed = format!(
        "{}.{}",
        encode(header.as_bytes()),
        encode(payload.as_bytes())
    );

    let form = match input.choice("key_form") {
        // The value of the other mode is not a choice of a new token.
        super::DETECT => super::TEXT,
        form => form,
    };
    let key = key::read(input.text("key"), form)?.into_iter().next();
    let key = key
        .ok_or_else(|| Problem::new("The key is empty.").in_field("key"))?
        .key;
    let (signature, warning, key) = sign(algorithm, &key, signed.as_bytes())?;
    let token = format!("{signed}.{}", encode(&signature));

    let mut report = Report::new()
        // Whoever has the token has its rights.
        .with(Text::new("Token", token, Language::Plain, "token").secret());
    if let Some(warning) = warning {
        report = report.note(Tone::Caution, warning);
    }
    let mut facts = vec![Fact::new("Algorithm", algorithm.id), Fact::new("Key", key)];
    if let Some([(_, issued), (_, expires)]) = numbers {
        for (name, time) in [("Issued", issued), ("Expires", expires)] {
            let text = clock.date_time(time).unwrap_or_else(|| time.to_string());
            facts.push(Fact::new(name, text).note(clock.distance(time)));
        }
    }
    Ok(report.facts("Signature", facts))
}

/// Returns the signature, a warning about a weak key, and the type of the key.
fn sign(
    algorithm: Algorithm,
    key: &Key,
    message: &[u8],
) -> Result<(Vec<u8>, Option<String>, String), Problem> {
    let id = algorithm.id;
    if let (Method::Hmac(hash), Key::Secret(secret)) = (algorithm.method, key) {
        // RFC 7518, 3.2: the secret has at least the length of the hash.
        let warning = (secret.len() < hash.length()).then(|| short_secret(id, secret.len(), hash));
        let kind = format!("Secret, {}", format::count(secret.len(), "byte"));
        return Ok((keys::hmac(hash, secret, message), warning, kind));
    }
    let wrong = || {
        Problem::new(format!(
            "{id} needs {}, but the key is {}.",
            algorithm.needs(),
            key.describe()
        ))
        .hint("Select another algorithm, or paste another key.")
        .in_field("key")
    };
    let public = key
        .public()
        .filter(|key| algorithm.fits(key))
        .ok_or_else(wrong)?;
    let Key::Private(private) = key else {
        return Err(Problem::new(
            "The key is a public key, but a signature needs the private key.",
        )
        .hint("Paste the private key.")
        .in_field("key"));
    };
    let scheme = algorithm.scheme().ok_or_else(wrong)?;
    let signature = private.sign(scheme, message).ok_or_else(|| {
        Problem::new(format!("The key cannot create a signature with {id}."))
            .hint("Use a longer key.")
            .in_field("key")
    })?;
    let kind = public.kind();
    let warning = match kind {
        KeyKind::Rsa(bits) if bits < SHORTEST_RSA_KEY => Some(short_rsa_key(bits)),
        _ => None,
    };
    Ok((signature, warning, kind.to_string()))
}

/// Returns the warning for a secret that is shorter than the hash.
pub fn short_secret(id: &str, length: usize, hash: keys::Hash) -> String {
    format!(
        "The secret has only {}. The standard requires at least {} for {id}.",
        format::count(length, "byte"),
        format::count(hash.length(), "byte"),
    )
}

/// Returns the warning for a short RSA key.
pub fn short_rsa_key(bits: usize) -> String {
    format!("The RSA key has only {bits} bits. Use at least {SHORTEST_RSA_KEY} bits.")
}
