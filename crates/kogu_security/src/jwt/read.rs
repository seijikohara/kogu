//! Reads a token and checks its signature and its times.

use kogu_tool::{Bytes, Fact, Input, Language, Problem, Report, Text, Tone, format};
use serde_json::{Map, Value};

use super::{
    algorithm::{Algorithm, Method},
    create::{short_rsa_key, short_secret},
    json,
    key::{self, Found, Key},
    token::{self, Token},
};
use crate::{
    clock::{Clock, LAST_SECOND},
    keys::{self, KeyKind, SHORTEST_RSA_KEY},
};

/// The start page ignores longer tokens. A header of HTTP permits some kilobytes.
const RECOGNIZED_LIMIT: usize = 100_000;
/// The first number that is probably an amount of milliseconds. As seconds, the number is
/// a time after the year 9999.
const MILLISECONDS: f64 = (LAST_SECOND + 1) as f64;

/// Reads the token of the form.
///
/// # Errors
///
/// Returns a problem if the text is not a signed token.
pub fn read(input: &Input, clock: &Clock) -> Result<Report, Problem> {
    let token = Token::read(input.text("source"))?;
    let key = input.text("key");
    let mut facts = Vec::new();
    let mut report = Report::new();
    let (tone, text) = signature_result(&token, key, input.choice("key_form"), &mut facts);
    report = report.note(tone, text);

    let payload = std::str::from_utf8(&token.payload).ok();
    let claims = payload.and_then(|text| serde_json::from_str::<Map<String, Value>>(text).ok());
    if let Some(claims) = &claims {
        report = time_notes(report, claims, clock);
        facts.extend(claim_facts(claims, clock));
    } else {
        let text = "The payload is not a JSON object, so the token has no claims.";
        report = report.note(Tone::Caution, text);
    }
    report = report.facts("Token", facts);
    report = match payload {
        Some(text) if claims.is_some() => {
            let text = json::pretty(text);
            report.with(Text::new("Payload", text, Language::Json, "payload"))
        }
        Some(text) => report.with(Text::new("Payload", text, Language::Plain, "payload")),
        None => report.with(Bytes {
            title: "Payload".to_owned(),
            content: token.payload.as_slice().into(),
            start: 0,
        }),
    };
    let header = json::pretty(&token.header_text);
    Ok(report.with(Text::new("Header", header, Language::Json, "header")))
}

/// Checks the signature. The function also adds the information of the header and of the
/// key to `facts`.
fn signature_result(token: &Token, key: &str, form: &str, facts: &mut Vec<Fact>) -> (Tone, String) {
    let id = token.header_value("alg");
    let header = [("Algorithm", id), ("Type", token.header_value("typ"))];
    for (name, value) in header
        .into_iter()
        .chain([("Key ID", token.header_value("kid"))])
    {
        facts.extend(value.map(|value| Fact::new(name, value)));
    }
    let Some(id) = id else {
        let text = "The header names no algorithm, so nobody can check the signature.";
        return (Tone::Bad, text.to_owned());
    };
    if id.eq_ignore_ascii_case("none") {
        let text = "The token has no signature, so anyone can change its content.";
        return (Tone::Bad, text.to_owned());
    }
    if key.trim().is_empty() {
        let text = "The signature is not checked, because the key is missing.";
        return (Tone::Plain, text.to_owned());
    }
    let Some(algorithm) = Algorithm::from_id(id) else {
        let text = format!("The signature is not checked, because the tool does not know {id}.");
        return (Tone::Caution, text);
    };
    // RFC 7515, 4.1.11: a receiver must know all extensions in the list.
    if let Some(extensions) = token.header.get("crit") {
        let text = format!(
            "The signature is not checked, because the token requires the extensions {extensions}."
        );
        return (Tone::Caution, text);
    }
    match key::read(key, form) {
        Ok(keys) => check(token, algorithm, keys, facts),
        Err(problem) => {
            let text = format!(
                "The signature is not checked. {} {}",
                problem.message, problem.hint
            );
            (Tone::Bad, text)
        }
    }
}

fn check(
    token: &Token,
    algorithm: Algorithm,
    keys: Vec<Found>,
    facts: &mut Vec<Fact>,
) -> (Tone, String) {
    let id = algorithm.id;
    let mut keys = keys;
    // A key set contains several keys with an ID. One key without the ID can still fit.
    if let Some(wanted) = token.header_value("kid")
        && keys.iter().all(|found| found.id.is_some())
    {
        keys.retain(|found| found.id.as_deref() == Some(wanted));
        if keys.is_empty() {
            let text = format!(
                "The signature is not checked, because no key has the ID \"{wanted}\" of the token."
            );
            return (Tone::Bad, text);
        }
    }
    let first = keys.first().map(|found| found.key.describe());
    let other_method = keys.iter().find_map(|found| {
        let only = found.algorithm.clone().filter(|only| only != id);
        only.filter(|_| fits(algorithm, &found.key))
    });
    keys.retain(|found| {
        let permits = found.algorithm.as_deref().is_none_or(|only| only == id);
        permits && fits(algorithm, &found.key)
    });
    let Some(first_fitting) = keys.first() else {
        if let Some(only) = other_method {
            let text = format!(
                "The signature is not checked. The token uses {id}, but the value alg of the key permits only {only}."
            );
            return (Tone::Bad, text);
        }
        let mut text = format!(
            "The signature is not checked. The token uses {id}, which needs {}, but the key is {}.",
            algorithm.needs(),
            first.unwrap_or_default()
        );
        if matches!(algorithm.method, Method::Hmac(_)) {
            text.push_str(" An attacker can use the text of a public key as the secret.");
        }
        return (Tone::Bad, text);
    };
    let valid = keys
        .iter()
        .find(|found| is_valid(token, algorithm, &found.key));
    let used = &valid.unwrap_or(first_fitting).key;
    facts.push(key_fact(used, algorithm));
    if valid.is_some() {
        return (Tone::Good, "The signature is valid.".to_owned());
    }
    let text = if token.signature.is_empty() {
        format!("The signature is missing, but the header names {id}.")
    } else {
        "The signature is not valid. The token changed, or the key is another one.".to_owned()
    };
    (Tone::Bad, text)
}

fn fits(algorithm: Algorithm, key: &Key) -> bool {
    match key.public() {
        Some(key) => algorithm.fits(&key),
        None => matches!(algorithm.method, Method::Hmac(_)),
    }
}

fn is_valid(token: &Token, algorithm: Algorithm, key: &Key) -> bool {
    let message = token.signed.as_bytes();
    match (algorithm.method, key) {
        (Method::Hmac(hash), Key::Secret(secret)) => {
            keys::hmac(hash, secret, message) == token.signature
        }
        _ => {
            let key = key.public().zip(algorithm.scheme());
            key.and_then(|(key, scheme)| key.verifies(scheme, message, &token.signature))
                .unwrap_or_default()
        }
    }
}

/// Returns the type of the key. A weak key has a warning.
fn key_fact(key: &Key, algorithm: Algorithm) -> Fact {
    let (value, warning) = match (key.public(), key) {
        (Some(key), _) => {
            let warning = match key.kind() {
                KeyKind::Rsa(bits) if bits < SHORTEST_RSA_KEY => Some(short_rsa_key(bits)),
                _ => None,
            };
            (key.kind().to_string(), warning)
        }
        (None, Key::Secret(secret)) => {
            let value = format!("Secret, {}", format::count(secret.len(), "byte"));
            let warning = match algorithm.method {
                Method::Hmac(hash) if secret.len() < hash.length() => {
                    Some(short_secret(algorithm.id, secret.len(), hash))
                }
                _ => None,
            };
            (value, warning)
        }
        (None, _) => (String::new(), None),
    };
    let fact = Fact::new("Key", value);
    match warning {
        Some(warning) => fact.tone(Tone::Caution).note(warning),
        None => fact,
    }
}

/// A claim with a time.
enum Time {
    Missing,
    /// The number of seconds after 1970.
    Second(i64),
    /// The value is no time.
    Wrong(&'static str),
}

fn time(claims: &Map<String, Value>, name: &str) -> Time {
    let Some(value) = claims.get(name) else {
        return Time::Missing;
    };
    // RFC 7519 permits fractions of a second.
    let Some(second) = value.as_f64() else {
        return Time::Wrong("is not a number");
    };
    if (MILLISECONDS..MILLISECONDS * 1000.0).contains(&second) {
        return Time::Wrong(
            "is probably a number of milliseconds, but the standard requires seconds",
        );
    }
    if second.abs() >= MILLISECONDS {
        return Time::Wrong("is outside the range of a date");
    }
    // The comparison above keeps the number inside the range of the type.
    Time::Second(second.floor() as i64)
}

/// Adds the sentences about the times of the token.
fn time_notes(mut report: Report, claims: &Map<String, Value>, clock: &Clock) -> Report {
    for name in ["exp", "nbf", "iat"] {
        if let Time::Wrong(reason) = time(claims, name) {
            report = report.note(Tone::Caution, format!("The claim {name} {reason}."));
        }
    }
    match time(claims, "exp") {
        // RFC 7519, 4.1.4: the token is not valid at the time of the claim.
        Time::Second(second) if second <= clock.second() => {
            let text = format!("The token expired {}.", clock.distance(second));
            report = report.note(Tone::Bad, text);
        }
        Time::Missing => {
            let text = "The token never expires, because it has no expiration time.";
            report = report.note(Tone::Caution, text);
        }
        Time::Second(_) | Time::Wrong(_) => {}
    }
    if let Time::Second(second) = time(claims, "nbf")
        && second > clock.second()
    {
        let text = format!(
            "The token is not valid yet. It becomes valid {}.",
            clock.distance(second)
        );
        report = report.note(Tone::Caution, text);
    }
    report
}

/// Returns the registered claims of RFC 7519.
fn claim_facts(claims: &Map<String, Value>, clock: &Clock) -> Vec<Fact> {
    let mut facts = Vec::new();
    let texts = [
        ("Issuer", "iss"),
        ("Subject", "sub"),
        ("Audience", "aud"),
        ("Token ID", "jti"),
    ];
    for (name, claim) in texts {
        facts.extend(claims.get(claim).map(|value| Fact::new(name, plain(value))));
    }
    for (name, claim) in [("Issued", "iat"), ("Valid from", "nbf"), ("Expires", "exp")] {
        let fact = match time(claims, claim) {
            Time::Missing => continue,
            Time::Second(second) => {
                let text = clock.date_time(second);
                let text = text.unwrap_or_else(|| second.to_string());
                let is_early = claim != "exp" && second > clock.second();
                let is_late = claim == "exp" && second <= clock.second();
                let tone = match (is_early, is_late) {
                    (true, _) => Tone::Caution,
                    (_, true) => Tone::Bad,
                    _ => Tone::Plain,
                };
                Fact::new(name, text)
                    .tone(tone)
                    .note(clock.distance(second))
            }
            Time::Wrong(reason) => {
                let value = claims.get(claim).map(plain).unwrap_or_default();
                Fact::new(name, value)
                    .tone(Tone::Caution)
                    .note(format!("The value {reason}"))
            }
        };
        facts.push(fact);
    }
    facts
}

/// Returns a text without quotation marks, and a list of texts with commas.
fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(values) if values.iter().all(Value::is_string) => {
            let texts: Vec<_> = values.iter().filter_map(Value::as_str).collect();
            texts.join(", ")
        }
        value => value.to_string(),
    }
}

/// Returns the description of a token for the start page, or `None` for another text.
pub fn describe(text: &str, clock: &Clock) -> Option<String> {
    if text.len() > RECOGNIZED_LIMIT {
        return None;
    }
    let range = token::without_bearer(text);
    // The Base64 text of a JSON object starts with the letters.
    if !text[range].starts_with("ey") {
        return None;
    }
    let token = Token::read(text).ok()?;
    token.header_value("alg")?;
    let claims = serde_json::from_slice::<Map<String, Value>>(&token.payload).ok();
    let state = match claims.map(|claims| time(&claims, "exp")) {
        Some(Time::Second(second)) if second <= clock.second() => {
            format!(", expired {}", clock.distance(second))
        }
        Some(Time::Second(second)) => format!(", expires {}", clock.distance(second)),
        Some(Time::Missing) => " without an expiration time".to_owned(),
        Some(Time::Wrong(_)) | None => String::new(),
    };
    Some(format!("JSON Web Token{state}"))
}
