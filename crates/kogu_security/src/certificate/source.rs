//! Finds certificates, requests, and revocation lists in a text or in a file.

use std::ops::Range;

use kogu_tool::{Content, Problem};
use x509_parser::prelude::{
    CertificateRevocationList, FromDer as _, X509Certificate, X509CertificationRequest,
};

use crate::{bytes, pem};

/// The longest text or file, in bytes. The largest public revocation lists have some
/// 10 MB.
const SOURCE_LIMIT: u64 = 100_000_000;

/// The DER data in a text or in a file.
#[derive(Debug, Default)]
pub struct Source {
    pub certificates: Vec<Vec<u8>>,
    pub requests: Vec<Vec<u8>>,
    pub lists: Vec<Vec<u8>>,
    pub has_private_key: bool,
    /// The types of the PEM blocks that the tool does not read.
    pub other: Vec<String>,
    /// The number and the type of each damaged PEM block.
    pub damaged: Vec<(usize, String)>,
}

/// The type of a DER value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Certificate,
    Request,
    List,
}

/// Returns the type for the label of a PEM block.
pub fn kind_of_label(label: &str) -> Option<Kind> {
    match label {
        "CERTIFICATE" | "X509 CERTIFICATE" | "TRUSTED CERTIFICATE" => Some(Kind::Certificate),
        "CERTIFICATE REQUEST" | "NEW CERTIFICATE REQUEST" => Some(Kind::Request),
        "X509 CRL" => Some(Kind::List),
        _ => None,
    }
}

impl Source {
    /// Reads PEM blocks, DER data, or the Base64 or hexadecimal text of DER data.
    ///
    /// # Errors
    ///
    /// Returns a problem if the text contains nothing that the tool can show.
    pub fn read(content: Content<'_>) -> Result<Self, Problem> {
        let bytes = content.bytes(SOURCE_LIMIT)?;
        let text = std::str::from_utf8(&bytes).ok();
        if let Some(text) = text.filter(|text| pem::start(text).is_some()) {
            return Self::from_pem(text);
        }
        let source = Self::from_der(&bytes);
        let source = source.or_else(|| {
            let text = text?;
            Self::from_der(&bytes::from_base64(text)?)
        });
        let source = source.or_else(|| Self::from_der(&bytes::from_hex(text?)?));
        source.ok_or_else(|| {
            Problem::new("The source contains no certificate, no request, and no revocation list.")
                .hint("Paste a PEM text, or convert a PKCS #7 or PKCS #12 file with openssl first.")
                .in_field("source")
        })
    }

    fn from_pem(text: &str) -> Result<Self, Problem> {
        let mut source = Self::default();
        let mut first_damaged: Option<Range<usize>> = None;
        for (index, block) in pem::blocks(text).into_iter().enumerate() {
            if block.label.ends_with("PRIVATE KEY") {
                source.has_private_key = true;
                continue;
            }
            let Some(kind) = kind_of_label(block.label) else {
                source.other.push(block.label.to_owned());
                continue;
            };
            let content = block.content.and_then(|content| exact(kind, &content));
            let Some(content) = content else {
                source.damaged.push((index + 1, block.label.to_owned()));
                first_damaged.get_or_insert(block.place);
                continue;
            };
            source.add(kind, content);
        }
        if source.has_content() {
            return Ok(source);
        }
        if let Some(place) = first_damaged {
            return Err(Problem::new("The PEM block is damaged.")
                .hint("Copy the complete block with its BEGIN line and its END line.")
                .in_field("source")
                .at(place));
        }
        let message = if source.has_private_key {
            "The source contains only a private key.".to_owned()
        } else {
            let other = source.other.first().map_or("", String::as_str);
            format!("The PEM block {other} is not a certificate.")
        };
        Err(Problem::new(message)
            .hint("Paste a certificate, a certificate request, or a revocation list.")
            .in_field("source"))
    }

    /// Reads one DER value, or several certificates one after the other.
    fn from_der(bytes: &[u8]) -> Option<Self> {
        let mut source = Self::default();
        let mut rest = bytes;
        while let Ok((next, certificate)) = X509Certificate::from_der(rest) {
            source.certificates.push(certificate.as_raw().to_vec());
            rest = next;
        }
        for kind in [Kind::Request, Kind::List] {
            if !source.has_content()
                && let Some(content) = exact(kind, bytes)
            {
                source.add(kind, content);
            }
        }
        source.has_content().then_some(source)
    }

    fn add(&mut self, kind: Kind, content: Vec<u8>) {
        match kind {
            Kind::Certificate => self.certificates.push(content),
            Kind::Request => self.requests.push(content),
            Kind::List => self.lists.push(content),
        }
    }

    fn has_content(&self) -> bool {
        !(self.certificates.is_empty() && self.requests.is_empty() && self.lists.is_empty())
    }
}

/// Returns the bytes of a value without the data behind it, or `None` if the value has
/// another type.
fn exact(kind: Kind, bytes: &[u8]) -> Option<Vec<u8>> {
    let raw = match kind {
        Kind::Certificate => X509Certificate::from_der(bytes).ok()?.1.as_raw(),
        Kind::Request => X509CertificationRequest::from_der(bytes).ok()?.1.as_raw(),
        Kind::List => CertificateRevocationList::from_der(bytes).ok()?.1.as_raw(),
    };
    Some(raw.to_vec())
}
