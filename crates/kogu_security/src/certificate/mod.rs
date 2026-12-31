//! The tool that reads X.509 certificates, requests, and revocation lists.

mod chain;
mod extensions;
mod method;
mod names;
mod recognize;
mod source;
#[cfg(test)]
mod tests;

use std::time::SystemTime;

use kogu_tool::{
    Cell, Clip, Column, Content, Control, Download, Fact, Field, Group, Info, Input, Language,
    Note, Part, Problem, Recognition, Report, Table, Tone, Tool, format,
};
use sha1::Sha1;
use sha2::{Digest as _, Sha256};
use x509_parser::prelude::{
    CertificateRevocationList, FromDer as _, ParsedCriAttribute, ParsedExtension, X509Certificate,
    X509CertificationRequest, X509Extension,
};

use crate::{
    bytes,
    clock::{Clock, LAST_SECOND},
    keys::SHORTEST_RSA_KEY,
    pem,
};
use method::Check;
use source::Source;

static INFO: Info = Info {
    id: "certificate",
    name: "Certificate",
    summary: "Read X.509 certificates, requests, and revocation lists",
    group: Group::Security,
    keywords: &[
        "x509", "pem", "der", "crt", "cer", "csr", "crl", "ssl", "tls", "chain",
    ],
    icon: "file-badge",
    contacts: None,
};

/// Two example certificates that protect nothing. They are valid until 2046.
const EXAMPLE: &str = include_str!("../../testdata/certificates/example.pem");

/// The remaining time that gets a warning, in seconds. Many authorities renew their
/// certificates 30 days before the end.
const EXPIRY_WARNING: i64 = 30 * 24 * 3600;
/// The number of certificates that the result shows completely. A bundle of a system has
/// more than 100.
const DETAILS_LIMIT: usize = 20;
/// The number of rows of a revocation list in the window.
const REVOKED_LIMIT: usize = 10_000;
/// The number of host names in one line. The tree contains all of them.
const HOSTS_SHOWN: usize = 50;

/// Reads X.509 certificates, requests, and revocation lists.
#[derive(Debug)]
pub struct Certificate;

impl Tool for Certificate {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn fields(&self, _: &Input) -> Vec<Field> {
        vec![
            Field::content("source", "Certificate", Language::Pem)
                .hint("Paste a PEM text or Base64, or drop a file"),
        ]
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        read(input.content("source"), &Clock::system(), control)
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        recognize::recognize(clip, &Clock::system())
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        Some(Input::new(mode).with("source", EXAMPLE))
    }
}

/// Describes certificates as the tool Certificate does.
///
/// The first certificate belongs to the server, and each further one signed the
/// certificate before it, as in a TLS handshake. Each value is the DER form of one
/// certificate. The function shows the remaining time relative to `now`.
///
/// The result starts with the conclusion about the chain, if there are two or more
/// certificates. Each certificate then has a sentence about its validity, its values, its
/// extensions, and its files. A damaged certificate has only a sentence. Without a
/// certificate, the result is empty.
///
/// The function does not check whether macOS trusts the certificates, and it does not
/// compare the names with a host.
pub fn certificate_report<T: AsRef<[u8]>>(certificates: &[T], now: SystemTime) -> Report {
    let ders: Vec<_> = certificates.iter().map(AsRef::as_ref).collect();
    // Only a canceled run has a problem, and nobody can cancel the new control.
    describe(&ders, &Clock::at(now), &Control::default()).unwrap_or_default()
}

fn read(content: Content<'_>, clock: &Clock, control: &Control) -> Result<Report, Problem> {
    let source = Source::read(content)?;
    let ders: Vec<_> = source.certificates.iter().map(Vec::as_slice).collect();
    let mut report = describe(&ders, clock, control)?;
    for der in &source.requests {
        control.check()?;
        request(&mut report, der, clock);
    }
    for der in &source.lists {
        control.check()?;
        list(&mut report, der, clock, control)?;
    }

    // The conclusion about the content stays the first sentence.
    let mut notes = Vec::new();
    if source.has_private_key {
        let text = "The source also contains a private key. The result does not show the key.";
        notes.push((Tone::Caution, text.to_owned()));
    }
    for (number, label) in &source.damaged {
        let text = format!("The PEM block {number} ({label}) is damaged.");
        notes.push((Tone::Bad, text));
    }
    if !source.other.is_empty() {
        let text = format!(
            "The result does not contain the PEM blocks of other types: {}.",
            source.other.join(", ")
        );
        notes.push((Tone::Plain, text));
    }
    let notes = notes
        .into_iter()
        .map(|(tone, text)| Part::Note(Note { tone, text }));
    let position = report.parts.len().min(1);
    report.parts.splice(position..position, notes);
    Ok(report)
}

/// Describes certificates in the DER form.
fn describe(ders: &[&[u8]], clock: &Clock, control: &Control) -> Result<Report, Problem> {
    let mut report = Report::new();
    let mut certificates = Vec::with_capacity(ders.len());
    for (index, der) in ders.iter().enumerate() {
        control.check()?;
        match X509Certificate::from_der(der) {
            Ok((_, certificate)) => certificates.push(certificate),
            Err(_) => {
                let text = format!("Certificate {} is damaged.", index + 1);
                report = report.note(Tone::Bad, text);
            }
        }
    }
    let conclusion = match certificates.as_slice() {
        [] => None,
        [certificate] => chain::own_signature(certificate),
        certificates => Some(chain::conclusion(certificates, control)?),
    };
    if let Some((tone, text)) = conclusion {
        report.parts.insert(0, Part::Note(Note { tone, text }));
    }
    if certificates.len() > DETAILS_LIMIT {
        report.push(overview(&certificates, clock));
        let text = format!("The details contain only the first {DETAILS_LIMIT} certificates.");
        report = report.note(Tone::Plain, text);
    }
    let is_single = certificates.len() == 1;
    for (index, certificate) in certificates.iter().take(DETAILS_LIMIT).enumerate() {
        control.check()?;
        let number = (!is_single).then_some(index + 1);
        push_certificate(&mut report, certificate, number, clock);
    }
    Ok(report)
}

/// Returns a table with one row per certificate.
fn overview(certificates: &[X509Certificate<'_>], clock: &Clock) -> Table {
    let rows = certificates.iter().enumerate().map(|(index, certificate)| {
        let end = certificate.validity().not_after.timestamp();
        let (tone, _) = validity(certificate, clock);
        let tone = if tone == Tone::Good {
            Tone::Plain
        } else {
            tone
        };
        vec![
            Cell::ordered((index + 1).to_string(), index as f64),
            names::short(certificate.subject()).into(),
            names::short(certificate.issuer()).into(),
            Cell::ordered(end_text(clock, end), end as f64).tone(tone),
        ]
    });
    Table {
        title: "Certificates".to_owned(),
        columns: vec![
            Column::number("Number"),
            Column::new("Subject"),
            Column::new("Issuer"),
            Column::new("Valid until"),
        ],
        rows: rows.collect(),
    }
}

fn date_time(clock: &Clock, second: i64) -> String {
    let text = clock.date_time(second);
    text.unwrap_or_else(|| second.to_string())
}

/// Returns the end of a certificate.
fn end_text(clock: &Clock, second: i64) -> String {
    if second == LAST_SECOND {
        "No expiry".to_owned()
    } else {
        date_time(clock, second)
    }
}

/// Returns the conclusion about the time of a certificate, without the subject of the
/// sentence.
fn validity(certificate: &X509Certificate<'_>, clock: &Clock) -> (Tone, String) {
    let start = certificate.validity().not_before.timestamp();
    let end = certificate.validity().not_after.timestamp();
    let now = clock.second();
    if now < start {
        let text = format!(
            "is not valid yet. It becomes valid {}.",
            clock.distance(start)
        );
        (Tone::Bad, text)
    } else if now > end {
        (Tone::Bad, format!("expired {}.", clock.distance(end)))
    } else if end == LAST_SECOND {
        let text = "is in its validity period. It has no expiry date.";
        (Tone::Good, text.to_owned())
    } else if end - now < EXPIRY_WARNING {
        (Tone::Caution, format!("expires {}.", clock.distance(end)))
    } else {
        let text = format!(
            "is in its validity period. It expires {}.",
            clock.distance(end)
        );
        (Tone::Good, text)
    }
}

fn push_certificate(
    report: &mut Report,
    certificate: &X509Certificate<'_>,
    number: Option<usize>,
    clock: &Clock,
) {
    let name = names::short(certificate.subject());
    let subject = number.map_or_else(
        || "The certificate".to_owned(),
        |number| format!("Certificate {number} ({name})"),
    );
    let mut notes = Vec::new();
    let (tone, text) = validity(certificate, clock);
    notes.push((tone, format!("{subject} {text}")));
    let key = method::key_type(certificate.public_key());
    if let Some(bits) = key.short {
        let text = format!(
            "{subject} has an RSA key with only {bits} bits. The minimum is {SHORTEST_RSA_KEY} bits."
        );
        notes.push((Tone::Bad, text));
    }
    let method = method::method(&certificate.signature_algorithm);
    // Nobody checks the signature of a root certificate, because the system contains its key.
    let is_root = certificate.subject().as_raw() == certificate.issuer().as_raw();
    if let Some(hash) = method.weak_hash.filter(|_| !is_root) {
        let text = format!("{subject} has a signature with {hash}, which is not secure.");
        notes.push((Tone::Bad, text));
    }
    for (tone, text) in notes {
        report.push(Note { tone, text });
    }

    let start = certificate.validity().not_before.timestamp();
    let end = certificate.validity().not_after.timestamp();
    let mut facts = vec![
        Fact::new("Subject", names::distinguished(certificate.subject())),
        Fact::new("Issuer", names::distinguished(certificate.issuer())).note(if is_root {
            "The certificate has its own name as the issuer."
        } else {
            ""
        }),
        Fact::new("Valid from", date_time(clock, start)).note(clock.distance(start)),
        Fact::new("Valid until", end_text(clock, end)).note(if end == LAST_SECOND {
            // RFC 5280 calls the time "no well-defined expiration date".
            "The certificate contains the last second of the year 9999.".to_owned()
        } else {
            clock.distance(end)
        }),
        Fact::new(
            "Serial number",
            bytes::hex_with_colons(certificate.raw_serial()),
        ),
        Fact::new("Public key", key.name),
        Fact::new("Signature method", method.name),
    ];
    facts.extend(usage_facts(certificate.extensions(), true));
    facts.extend([
        Fact::new(
            "SHA-256 fingerprint",
            bytes::hex_with_colons(&Sha256::digest(certificate.as_raw())),
        ),
        Fact::new(
            "SHA-1 fingerprint",
            bytes::hex_with_colons(&Sha1::digest(certificate.as_raw())),
        ),
        public_key_hash(certificate.public_key().raw),
    ]);
    let title = number.map_or_else(
        || "Certificate".to_owned(),
        |number| format!("Certificate {number}: {name}"),
    );
    *report = std::mem::take(report).facts(title, facts);
    if let Some(tree) = extensions::tree("Extensions", certificate.extensions(), clock) {
        report.push(tree);
    }
    push_files(report, &file_name(&name), certificate.as_raw());
}

/// Returns the hash that HTTP public key pinning and `curl --pinnedpubkey` use.
fn public_key_hash(key: &[u8]) -> Fact {
    let hash = data_encoding::BASE64.encode(&Sha256::digest(key));
    Fact::new("Public key SHA-256", hash)
}

/// Returns the most important values of the extensions.
fn usage_facts(all: &[X509Extension<'_>], is_certificate: bool) -> Vec<Fact> {
    let parsed = || all.iter().map(X509Extension::parsed_extension);
    let mut facts = Vec::new();
    let constraints = parsed().find_map(|extension| match extension {
        ParsedExtension::BasicConstraints(constraints) => Some(constraints),
        _ => None,
    });
    let authority = match constraints {
        Some(constraints) if constraints.ca => match constraints.path_len_constraint {
            Some(length) => format!("Yes, path length {length}"),
            None => "Yes".to_owned(),
        },
        _ => "No".to_owned(),
    };
    if is_certificate || constraints.is_some() {
        facts.push(Fact::new("Certificate authority", authority));
    }
    for extension in parsed() {
        match extension {
            ParsedExtension::KeyUsage(usage) => {
                let usage = extensions::key_usage(usage).join(", ");
                facts.push(Fact::new("Key usage", usage));
            }
            ParsedExtension::ExtendedKeyUsage(usage) => {
                let purposes = extensions::purposes(usage).join(", ");
                facts.push(Fact::new("Purposes", purposes));
            }
            _ => {}
        }
    }
    let hosts = extensions::host_names(parsed());
    if !hosts.is_empty() {
        let more = hosts.len().saturating_sub(HOSTS_SHOWN);
        let shown = hosts[..hosts.len() - more].join(", ");
        let fact = Fact::new("Host names", shown);
        facts.push(if more > 0 {
            fact.note(format!("and {} more", format::number(more as u64)))
        } else {
            fact
        });
    }
    facts
}

/// Returns the name of a saved file without an extension. A name in a certificate can
/// contain a path.
fn file_name(name: &str) -> String {
    /// The longest name of a file without its extension, in characters.
    const LIMIT: usize = 80;
    let is_safe = |character: char| character.is_alphanumeric() || matches!(character, '.' | '-');
    let name: String = name
        .chars()
        .take(LIMIT)
        .map(|character| if is_safe(character) { character } else { '-' })
        .collect();
    let name = name.trim_matches(['.', '-']);
    if name.is_empty() {
        "certificate".to_owned()
    } else {
        name.to_owned()
    }
}

fn push_files(report: &mut Report, name: &str, der: &[u8]) {
    let size = format::bytes(der.len() as u64);
    report.push(Download {
        file_name: format!("{name}.der"),
        content: der.into(),
        detail: format!("DER, {size}"),
    });
    let pem = pem::write("CERTIFICATE", der);
    report.push(Download {
        detail: format!("PEM, {}", format::bytes(pem.len() as u64)),
        file_name: format!("{name}.pem"),
        content: pem.into_bytes().into(),
    });
}

fn request(report: &mut Report, der: &[u8], clock: &Clock) {
    let Ok((_, request)) = X509CertificationRequest::from_der(der) else {
        return;
    };
    let info = &request.certification_request_info;
    let method = method::method(&request.signature_algorithm);
    let check = method::check(
        &request.signature_algorithm,
        info.raw,
        &request.signature_value.data,
        &info.subject_pki,
    );
    let (tone, text) = match check {
        Check::Valid => (
            Tone::Good,
            "The request is complete, and its signature is valid.".to_owned(),
        ),
        Check::Wrong => (
            Tone::Bad,
            "The signature of the request is wrong. The request changed.".to_owned(),
        ),
        Check::Unknown => (
            Tone::Caution,
            format!(
                "The tool cannot check the signature of the request with the method {}.",
                method.name
            ),
        ),
    };
    report.push(Note { tone, text });
    let key = method::key_type(&info.subject_pki);
    if let Some(bits) = key.short {
        let text = format!(
            "The request has an RSA key with only {bits} bits. The minimum is {SHORTEST_RSA_KEY} bits."
        );
        report.push(Note {
            tone: Tone::Bad,
            text,
        });
    }
    let requested: Vec<_> = info
        .iter_attributes()
        .filter_map(|attribute| match attribute.parsed_attribute() {
            ParsedCriAttribute::ExtensionRequest(request) => Some(&request.extensions),
            _ => None,
        })
        .flatten()
        .cloned()
        .collect();
    let mut facts = vec![
        Fact::new("Subject", names::distinguished(&info.subject)),
        Fact::new("Public key", key.name),
        Fact::new("Signature method", method.name),
    ];
    facts.extend(usage_facts(&requested, false));
    facts.push(public_key_hash(info.subject_pki.raw));
    *report = std::mem::take(report).facts("Certificate request", facts);
    if let Some(tree) = extensions::tree("Requested extensions", &requested, clock) {
        report.push(tree);
    }
}

fn list(report: &mut Report, der: &[u8], clock: &Clock, control: &Control) -> Result<(), Problem> {
    let Ok((_, list)) = CertificateRevocationList::from_der(der) else {
        return Ok(());
    };
    let revoked = &list.tbs_cert_list.revoked_certificates;
    let amount = format::count(revoked.len(), "revoked certificate");
    let next = list.next_update().map(|time| time.timestamp());
    let issued = list.last_update().timestamp();
    let (tone, text) = match next {
        _ if issued > clock.second() => (
            Tone::Caution,
            format!(
                "The list is not valid yet. It contains {amount}. It becomes valid {}.",
                clock.distance(issued)
            ),
        ),
        // RFC 5280, 5.1.2.5, requires the time of the next list.
        None => (
            Tone::Caution,
            format!(
                "The list does not say when the next list is due, so it can be out of date. It contains {amount}."
            ),
        ),
        Some(next) if next < clock.second() => (
            Tone::Caution,
            format!(
                "The list is out of date. It contains {amount}. The next list was due {}.",
                clock.distance(next)
            ),
        ),
        Some(_) => (
            Tone::Good,
            format!("The list is current. It contains {amount}."),
        ),
    };
    report.push(Note { tone, text });
    report.push(Note {
        tone: Tone::Plain,
        text: "The signature of the list is not checked, because the key of the issuer is not in the list."
            .to_owned(),
    });
    let mut facts = vec![
        Fact::new("Issuer", names::distinguished(list.issuer())),
        Fact::new("Issued", date_time(clock, issued)).note(clock.distance(issued)),
    ];
    if let Some(next) = next {
        facts.push(Fact::new("Next list", date_time(clock, next)).note(clock.distance(next)));
    }
    if let Some(number) = list.crl_number() {
        facts.push(Fact::new("CRL number", number.to_string()));
    }
    facts.push(Fact::new(
        "Signature method",
        method::method(&list.signature_algorithm).name,
    ));
    *report = std::mem::take(report).facts("Certificate revocation list", facts);
    if revoked.len() > REVOKED_LIMIT {
        let text = format!(
            "The table contains only the first {} of {amount}.",
            format::number(REVOKED_LIMIT as u64)
        );
        report.push(Note {
            tone: Tone::Caution,
            text,
        });
    }
    let mut rows = Vec::with_capacity(revoked.len().min(REVOKED_LIMIT));
    for revoked in revoked.iter().take(REVOKED_LIMIT) {
        control.check()?;
        let time = revoked.revocation_date.timestamp();
        let reason = revoked.reason_code();
        let reason = reason.map(|(_, reason)| extensions::reason_text(reason.0));
        rows.push(vec![
            bytes::hex_with_colons(revoked.raw_serial()).into(),
            Cell::ordered(date_time(clock, time), time as f64),
            reason.unwrap_or_default().into(),
        ]);
    }
    if !rows.is_empty() {
        report.push(Table {
            title: "Revoked certificates".to_owned(),
            columns: vec![
                Column::code("Serial number"),
                Column::new("Revoked"),
                Column::new("Reason"),
            ],
            rows,
        });
    }
    if let Some(tree) = extensions::tree("Extensions", list.extensions(), clock) {
        report.push(tree);
    }
    Ok(())
}
