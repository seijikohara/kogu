//! The conclusion about a certificate.

use std::{
    net::IpAddr,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use kogu_security::certificate_report;
use kogu_tool::{Fact, Report, Tone, format};
use rustls::{
    CertificateError, Error,
    client::verify_server_name,
    pki_types::{CertificateDer, ServerName, UnixTime},
    server::ParsedCertificate,
};
use x509_parser::prelude::{FromDer as _, GeneralName, X509Certificate};

use super::{Handshake, Session, Target};
use crate::{
    connect::distrust,
    trust::{Presented, Verifier},
};

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
/// The remaining time that needs the attention of the user, in seconds.
const EXPIRY_WARNING: i64 = 30 * DAY;
/// The number of names in a sentence. The part about the certificate contains all names.
const NAMES_LIMIT: usize = 5;

/// Describes the certificates and the connection.
pub fn report(
    target: &Target,
    handshake: &Handshake,
    verifier: &Verifier,
    now: SystemTime,
) -> Report {
    let presented = &handshake.presented;
    let mut report = Report::new();
    for (tone, text) in conclusions(&target.name, presented, verifier, now) {
        report = report.note(tone, text);
    }
    if let Err(problem) = &handshake.session {
        let text = format!("The handshake did not end. {}", problem.message);
        report = report.note(Tone::Caution, text);
    }
    report = report.facts("Connection", facts(target, handshake));
    let certificates = certificate_report(&presented.chain, now);
    report.parts.extend(certificates.parts);
    report
}

/// Returns one sentence for each problem, or the good conclusion.
fn conclusions(
    name: &str,
    presented: &Presented,
    verifier: &Verifier,
    now: SystemTime,
) -> Vec<(Tone, String)> {
    let Some((first, _)) = presented.chain.split_first() else {
        return Vec::new();
    };
    let Ok((_, certificate)) = X509Certificate::from_der(first) else {
        return vec![(Tone::Bad, "The certificate is damaged.".to_owned())];
    };
    let now = now.duration_since(UNIX_EPOCH).unwrap_or_default();
    let now = i64::try_from(now.as_secs()).unwrap_or(i64::MAX);
    let start = certificate.validity().not_before.timestamp();
    let end = certificate.validity().not_after.timestamp();
    let names = names(&certificate);
    let is_match = has_name(first, name);

    let mut problems = Vec::new();
    if !is_match {
        problems.push((Tone::Bad, mismatch(name, &names)));
    }
    if now < start {
        let text = format!(
            "The certificate is not valid yet. It becomes valid in {}.",
            length(start - now)
        );
        problems.push((Tone::Bad, text));
    } else if now > end {
        let text = format!("The certificate expired {} ago.", length(now - end));
        problems.push((Tone::Bad, text));
    }

    // macOS reports only one problem. A correct name and a correct time leave the question
    // whether macOS trusts the authority.
    let own_name = names.first().map(|name| name.replacen('*', "www", 1));
    let checked_name = if is_match { None } else { own_name };
    let checked_name = checked_name.as_deref().unwrap_or(name);
    let time = now.min(end).max(start);
    let trust = trust(presented, checked_name, verifier, time);
    let is_trusted = trust.is_ok();
    match trust {
        Ok(()) if problems.is_empty() => {
            let tone = if end - now <= EXPIRY_WARNING {
                Tone::Caution
            } else {
                Tone::Good
            };
            let text = format!(
                "macOS trusts the certificate for {name}. The certificate expires in {}.",
                length(end - now)
            );
            problems.push((tone, text));
        }
        Ok(()) if !is_match => {
            let text = "macOS trusts the authority of the certificate.";
            problems.push((Tone::Plain, text.to_owned()));
        }
        Ok(()) => {}
        // The first sentence already contains the wrong name.
        Err(Error::InvalidCertificate(CertificateError::NotValidForName)) if !is_match => {}
        Err(Error::InvalidCertificate(reason)) => {
            problems.push((Tone::Bad, distrust(name, &reason)));
        }
        Err(error) => {
            let text = format!("macOS could not check the certificate. {error}.");
            problems.push((Tone::Bad, text));
        }
    }
    let is_self_signed = certificate.issuer().as_raw() == certificate.subject().as_raw();
    if is_trusted && presented.chain.len() == 1 && !is_self_signed {
        let text = "The server sent no intermediate certificate. macOS found the issuer by itself, but other clients can reject the connection.";
        problems.push((Tone::Caution, text.to_owned()));
    }
    problems
}

/// Asks macOS whether it trusts the certificates for a name at a time.
fn trust(presented: &Presented, name: &str, verifier: &Verifier, second: i64) -> Result<(), Error> {
    let Some((first, others)) = presented.chain.split_first() else {
        return Err(Error::NoCertificatesPresented);
    };
    let name = ServerName::try_from(name)
        .map_err(|_| Error::InvalidCertificate(CertificateError::NotValidForName))?;
    let time = Duration::from_secs(u64::try_from(second).unwrap_or_default());
    let time = UnixTime::since_unix_epoch(time);
    let response = &presented.ocsp_response;
    verifier
        .verify_server_cert(first, others, &name, response, time)
        .map(|_| ())
}

/// Returns whether a certificate contains a name. A name with `*` covers one label.
fn has_name(certificate: &CertificateDer<'_>, name: &str) -> bool {
    let Ok(name) = ServerName::try_from(name) else {
        return false;
    };
    ParsedCertificate::try_from(certificate)
        .and_then(|certificate| verify_server_name(&certificate, &name))
        .is_ok()
}

/// Returns the names and the addresses of servers in a certificate.
fn names(certificate: &X509Certificate<'_>) -> Vec<String> {
    let Ok(Some(extension)) = certificate.subject_alternative_name() else {
        return Vec::new();
    };
    let names = extension.value.general_names.iter();
    let names = names.filter_map(|name| match name {
        GeneralName::DNSName(name) => Some((*name).to_owned()),
        GeneralName::IPAddress(bytes) => address(bytes).map(|address| address.to_string()),
        _ => None,
    });
    names.collect()
}

fn address(bytes: &[u8]) -> Option<IpAddr> {
    if let Ok(bytes) = <[u8; 4]>::try_from(bytes) {
        return Some(bytes.into());
    }
    <[u8; 16]>::try_from(bytes).ok().map(IpAddr::from)
}

fn mismatch(name: &str, names: &[String]) -> String {
    let start = format!("The certificate is not valid for {name}.");
    if names.is_empty() {
        return format!("{start} It contains no name of a server.");
    }
    let shown = names[..names.len().min(NAMES_LIMIT)].join(", ");
    match names.len().saturating_sub(NAMES_LIMIT) {
        0 => format!("{start} It is valid for {shown}."),
        more => format!("{start} It is valid for {shown}, and {more} more."),
    }
}

/// Returns a number of seconds in the largest unit with at least two complete parts, such
/// as `47 hours`.
fn length(seconds: i64) -> String {
    let (unit, noun) = match seconds {
        ..7200 => (MINUTE, "minute"),
        7200..172_800 => (HOUR, "hour"),
        _ => (DAY, "day"),
    };
    format::count(usize::try_from(seconds / unit).unwrap_or_default(), noun)
}

fn facts(target: &Target, handshake: &Handshake) -> Vec<Fact> {
    let none = || "None".to_owned();
    let mut facts = vec![
        Fact::new("Address", handshake.address.to_string()),
        Fact::new("Checked name", &target.name),
    ];
    if let Ok(session) = &handshake.session {
        let Session {
            version,
            cipher,
            protocol,
            duration,
        } = session;
        let protocol_note = match protocol.as_deref() {
            Some("h2") => "The server supports HTTP/2.",
            Some(_) => "",
            None => "The server selected no protocol with ALPN.",
        };
        facts.extend([
            Fact::new("Version", version.clone().unwrap_or_else(none)),
            Fact::new("Cipher suite", cipher.clone().unwrap_or_else(none)),
            Fact::new(
                "Application protocol",
                protocol.clone().unwrap_or_else(none),
            )
            .note(protocol_note),
            Fact::new("Handshake", format::duration(*duration)),
        ]);
    }
    let response = &handshake.presented.ocsp_response;
    let response = if response.is_empty() {
        Fact::new("OCSP response", "None").note("The server sent no proof against a revocation.")
    } else {
        Fact::new("OCSP response", "Included").note("macOS received the response for its check.")
    };
    facts.push(response);
    facts
}
