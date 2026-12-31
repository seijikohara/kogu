//! Tells the start page what a pasted text or a file contains.

use std::path::Path;

use kogu_tool::{Clip, Confidence, Input, Recognition, Start, format};
use x509_parser::prelude::{
    CertificateRevocationList, FromDer as _, X509Certificate, X509CertificationRequest,
};

use super::{
    names,
    source::{Kind, kind_of_label},
};
use crate::{
    clock::{Clock, LAST_SECOND},
    pem,
};

/// The part of a long text or of a file that the start page examines, in bytes.
const START: usize = 65_536;
const EXTENSIONS: &[&str] = &["crt", "cer", "pem", "der", "csr", "crl"];

/// Returns what a value is, or `None` if the value contains no certificate.
pub fn recognize(clip: Clip<'_>, clock: &Clock) -> Option<Recognition> {
    match clip {
        Clip::Text(text) => {
            let start = &text[..text.floor_char_boundary(START)];
            let (position, description) = describe_pem(start, text, clock)?;
            let confidence = if position == 0 {
                Confidence::Certain
            } else {
                Confidence::Likely
            };
            let input = Input::new("").with("source", text);
            Some(Recognition::new(confidence, description, input))
        }
        Clip::Paths([path]) => {
            let description = describe_file(path, Start::read(path, START as u64)?, clock)?;
            let input = Input::new("").with("source", vec![path.clone()]);
            Some(Recognition::new(Confidence::Likely, description, input))
        }
        Clip::Paths(_) | Clip::Picture(_) => None,
    }
}

/// Returns the description of a file with a certificate. Only the name can show the type if
/// the content is not on this Mac.
pub(super) fn describe_file(path: &Path, start: Start, clock: &Clock) -> Option<String> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    if !EXTENSIONS.contains(&extension.as_str()) {
        return None;
    }
    let Some(start) = start.content() else {
        let description = match extension.as_str() {
            // The file can also contain a key.
            "pem" => "PEM file",
            "csr" => "Certificate request file",
            "crl" => "Certificate revocation list file",
            _ => "Certificate file",
        };
        return Some(description.to_owned());
    };
    if let Ok(text) = std::str::from_utf8(&start) {
        return describe_pem(text, text, clock).map(|(_, description)| description);
    }
    [Kind::Certificate, Kind::Request, Kind::List]
        .into_iter()
        .find_map(|kind| describe_der(kind, &start, clock))
        .map(|description| format!("Certificate{description}"))
}

/// Returns the position of the first block and its description. The function counts the
/// certificates only in a text that is short enough.
fn describe_pem(start: &str, text: &str, clock: &Clock) -> Option<(usize, String)> {
    pem::start(start)?;
    let blocks = pem::blocks(start);
    let first = blocks.iter().find_map(|block| {
        let kind = kind_of_label(block.label)?;
        let description = describe_der(kind, block.content.as_ref()?, clock)?;
        Some((block.place.start, kind, description))
    });
    let (position, kind, description) = first?;
    let is_complete = start.len() == text.len();
    let amount = blocks
        .iter()
        .filter(|block| kind_of_label(block.label) == Some(Kind::Certificate))
        .count();
    if kind == Kind::Certificate && amount > 1 {
        let amount = if is_complete {
            format::count(amount, "certificate")
        } else {
            format!("More than {amount} certificates")
        };
        return Some((position, format!("{amount}, the first{description}")));
    }
    Some((position, format!("Certificate{description}")))
}

/// Returns the end of the description, such as ` for www.example.com`.
fn describe_der(kind: Kind, der: &[u8], clock: &Clock) -> Option<String> {
    Some(match kind {
        Kind::Certificate => {
            let (_, certificate) = X509Certificate::from_der(der).ok()?;
            let end = certificate.validity().not_after.timestamp();
            let state = match end {
                LAST_SECOND => "without an expiry date".to_owned(),
                _ if end < clock.second() => format!("expired {}", clock.distance(end)),
                _ => format!("expires {}", clock.distance(end)),
            };
            let name = names::short(certificate.subject());
            format!(" for {name}, {state}")
        }
        Kind::Request => {
            let (_, request) = X509CertificationRequest::from_der(der).ok()?;
            let name = names::short(&request.certification_request_info.subject);
            format!(" request for {name}")
        }
        Kind::List => {
            let (_, list) = CertificateRevocationList::from_der(der).ok()?;
            format!(" revocation list of {}", names::short(list.issuer()))
        }
    })
}
