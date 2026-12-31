//! The parts of a token.

use std::{fmt, ops::Range};

use kogu_tool::{Problem, format, place};
use serde_json::{Map, Value};

use crate::bytes;

/// The longest token that the tool reads, in bytes. A usual token has some hundred bytes.
const TOKEN_LIMIT: usize = 10_000_000;
const BEARER: &str = "bearer";

/// A token in the compact form of RFC 7515.
pub struct Token {
    /// The JSON text of the header.
    pub header_text: String,
    /// The values of the header.
    pub header: Map<String, Value>,
    pub payload: Vec<u8>,
    pub signature: Vec<u8>,
    /// The first two parts of the token. The signature belongs to them.
    pub signed: String,
}

/// Whoever has a token has its rights, so the output contains only the lengths.
impl fmt::Debug for Token {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Token")
            .field("signed", &self.signed.len())
            .field("signature", &self.signature.len())
            .finish_non_exhaustive()
    }
}

impl Token {
    /// Reads a token. Line breaks inside the token have no effect, because a terminal and
    /// a mail can add them.
    ///
    /// # Errors
    ///
    /// Returns a problem with the wrong bytes of the text.
    pub fn read(text: &str) -> Result<Self, Problem> {
        if text.len() > TOKEN_LIMIT {
            let limit = format::bytes(TOKEN_LIMIT as u64);
            return Err(Problem::new(format!("The token is longer than {limit}."))
                .hint("Paste a shorter token.")
                .in_field("source"));
        }
        let range = without_bearer(text);
        let token = &text[range.clone()];
        let amount = token.split('.').count();
        let mut parts = token.split('.');
        let (Some(header), Some(payload), Some(signature), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(wrong_amount(amount));
        };
        let start = range.start;
        let payload_start = start + header.len() + 1;
        let signature_start = payload_start + payload.len() + 1;
        let header_bytes = decode("header", header, start)?;
        let wrong_header = || {
            Problem::new("The header of the token is not a JSON object.")
                .hint("Copy the complete token.")
                .in_field("source")
                .at(start..start + header.len())
        };
        let header_text = String::from_utf8(header_bytes).map_err(|_| wrong_header())?;
        let values = serde_json::from_str(&header_text).map_err(|_| wrong_header())?;
        let mut signed = format!("{header}.{payload}");
        signed.retain(|character| !character.is_ascii_whitespace());
        Ok(Self {
            header_text,
            header: values,
            payload: decode("payload", payload, payload_start)?,
            signature: decode("signature", signature, signature_start)?,
            signed,
        })
    }

    /// Returns a text of the header, or `None` if the value is missing or not a text.
    pub fn header_value(&self, name: &str) -> Option<&str> {
        self.header.get(name)?.as_str()
    }
}

/// Returns the place of the token in a text that can start with `Bearer`.
pub fn without_bearer(text: &str) -> Range<usize> {
    let end = text.trim_end().len();
    let start = text.len() - text.trim_start().len();
    let Some(token) = text.get(start..end) else {
        return 0..0;
    };
    let word = token.get(..BEARER.len()).unwrap_or_default();
    if !word.eq_ignore_ascii_case(BEARER) {
        return start..end;
    }
    let rest = &token[BEARER.len()..];
    let spaces = rest.len() - rest.trim_start().len();
    if spaces == 0 {
        return start..end;
    }
    start + BEARER.len() + spaces..end
}

fn wrong_amount(amount: usize) -> Problem {
    // RFC 7516 defines five parts.
    if amount == 5 {
        return Problem::new("The token is encrypted, so the tool cannot read its claims.")
            .hint("Paste a signed token. A signed token has 3 parts.")
            .in_field("source");
    }
    let amount = format::count(amount, "part");
    Problem::new(format!("A token has 3 parts, but the text has {amount}."))
        .hint("Copy the complete token, including the two dots.")
        .in_field("source")
}

fn decode(name: &str, part: &str, start: usize) -> Result<Vec<u8>, Problem> {
    let is_digit =
        |character: char| character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '=');
    let wrong =
        part.find(|character: char| !is_digit(character) && !character.is_ascii_whitespace());
    if let Some(wrong) = wrong {
        let place = place::character(part, wrong);
        let message = format!(
            "The {name} contains the character \"{}\", which Base64 for URLs does not have.",
            part[place.clone()].escape_debug()
        );
        return Err(Problem::new(message)
            .hint("Copy the token again.")
            .in_field("source")
            .at(start + place.start..start + place.end));
    }
    bytes::from_base64url(part).ok_or_else(|| {
        Problem::new(format!("The {name} of the token is not complete."))
            .hint("Copy the complete token.")
            .in_field("source")
            .at(start..start + part.len())
    })
}
