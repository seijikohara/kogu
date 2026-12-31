//! Checks whether certificates form a chain.

use std::collections::HashMap;

use kogu_tool::{Control, Problem, Tone};
use x509_parser::prelude::{X509Certificate, X509Version};

use super::{
    method::{self, Check},
    names,
};

/// The number of certificates that a sentence can list.
const LISTED_LIMIT: usize = 20;
/// The number of issuers with the same name that the tool tries for one certificate. An
/// authority with a new key has two of them.
const CANDIDATE_LIMIT: usize = 10;

/// Returns the conclusion about two or more certificates.
///
/// # Errors
///
/// Returns a problem if the user canceled the tool.
pub fn conclusion(
    certificates: &[X509Certificate<'_>],
    control: &Control,
) -> Result<(Tone, String), Problem> {
    let mut by_name: HashMap<&[u8], Vec<usize>> = HashMap::new();
    for (index, certificate) in certificates.iter().enumerate() {
        let name = certificate.subject().as_raw();
        by_name.entry(name).or_default().push(index);
    }
    let mut issuers = Vec::with_capacity(certificates.len());
    for (index, certificate) in certificates.iter().enumerate() {
        control.check()?;
        issuers.push(issuer(certificates, index, certificate, &by_name));
    }

    // The chain starts at the certificate that signs no other one.
    let mut is_issuer = vec![false; certificates.len()];
    for issuer in &issuers {
        if let Issuer::Found(issuer) = issuer {
            is_issuer[*issuer] = true;
        }
    }
    let mut starts = (0..certificates.len()).filter(|index| !is_issuer[*index]);
    if let (Some(start), None) = (starts.next(), starts.next()) {
        let mut path = vec![start];
        let mut last = start;
        while let Issuer::Found(next) = issuers[last]
            && path.len() < certificates.len()
        {
            path.push(next);
            last = next;
        }
        let is_wrong = matches!(issuers[last], Issuer::Wrong(_) | Issuer::Unknown(_));
        if path.len() == certificates.len() && !is_wrong {
            let is_root_known = !matches!(issuers[last], Issuer::ItselfUnknown);
            return Ok(complete(certificates, &path, is_root_known));
        }
    }
    Ok(broken(certificates, &issuers))
}

/// Returns the conclusion about the signature of one certificate with its own name as the
/// issuer. `None` means that the signature is valid, or that another certificate is the
/// issuer.
pub fn own_signature(certificate: &X509Certificate<'_>) -> Option<(Tone, String)> {
    if certificate.issuer().as_raw() != certificate.subject().as_raw() {
        return None;
    }
    match signed_by(certificate, certificate) {
        Check::Valid => None,
        Check::Wrong => Some((
            Tone::Bad,
            "The certificate has its own name as the issuer, but its signature does not belong to its own key."
                .to_owned(),
        )),
        Check::Unknown => {
            let method = method::method(&certificate.signature_algorithm).name;
            let text = format!(
                "The tool cannot check the signature of the certificate with the method {method}."
            );
            Some((Tone::Caution, text))
        }
    }
}

/// The certificate that signed another one.
enum Issuer {
    Found(usize),
    /// The certificate has its own name as the issuer, and its own key signed it.
    Itself,
    /// The certificate has its own name as the issuer, but the tool does not know the
    /// method of its signature.
    ItselfUnknown,
    /// No certificate has the name of the issuer.
    Missing,
    /// The name fits, but the signature belongs to another key. The number can be the one
    /// of the certificate itself.
    Wrong(usize),
    /// The name fits, but the tool does not know the method.
    Unknown(usize),
}

fn issuer(
    certificates: &[X509Certificate<'_>],
    index: usize,
    certificate: &X509Certificate<'_>,
    by_name: &HashMap<&[u8], Vec<usize>>,
) -> Issuer {
    let name = certificate.issuer().as_raw();
    let mut result = Issuer::Missing;
    if name == certificate.subject().as_raw() {
        // An authority can sign its new key with its old one, so the search continues.
        result = match signed_by(certificate, certificate) {
            Check::Valid => return Issuer::Itself,
            Check::Wrong => Issuer::Wrong(index),
            Check::Unknown => Issuer::ItselfUnknown,
        };
    }
    let is_own = !matches!(result, Issuer::Missing);
    let candidates = by_name.get(name).into_iter().flatten().copied();
    for candidate in candidates.take(CANDIDATE_LIMIT) {
        if candidate == index {
            continue;
        }
        match signed_by(certificate, &certificates[candidate]) {
            Check::Valid => return Issuer::Found(candidate),
            _ if is_own => {}
            Check::Wrong => result = Issuer::Wrong(candidate),
            Check::Unknown => result = Issuer::Unknown(candidate),
        }
    }
    result
}

/// Compares the signature of a certificate with the key of another one.
fn signed_by(certificate: &X509Certificate<'_>, issuer: &X509Certificate<'_>) -> Check {
    method::check(
        &certificate.signature_algorithm,
        certificate.tbs_certificate.as_ref(),
        &certificate.signature_value.data,
        issuer.public_key(),
    )
}

/// Returns why a certificate must not sign other certificates. RFC 5280, 6.1.4, contains
/// the rules. Versions 1 and 2 cannot contain the extensions. The user decides whether to
/// trust a root certificate, so an old root certificate is permitted.
fn forbidden_issuer(
    certificate: &X509Certificate<'_>,
    number: usize,
    is_root: bool,
) -> Option<String> {
    let name = names::short(certificate.subject());
    let version = certificate.version();
    if version != X509Version::V3 {
        // The certificate contains the version minus 1.
        let version = u64::from(version.0) + 1;
        return (!is_root).then(|| {
            format!(
                "Certificate {number} ({name}) has version {version}, which cannot contain the permission to sign other certificates."
            )
        });
    }
    let constraints = certificate.basic_constraints().ok().flatten();
    if !constraints.is_some_and(|constraints| constraints.value.ca) {
        return Some(format!(
            "Certificate {number} ({name}) is not a certificate authority, so it must not sign other certificates."
        ));
    }
    // An unreadable extension gives no permission.
    let permits = match certificate.key_usage() {
        Ok(None) => true,
        Ok(Some(usage)) => usage.value.key_cert_sign(),
        Err(_) => false,
    };
    (!permits).then(|| {
        format!(
            "The key usage of certificate {number} ({name}) does not permit it to sign other certificates."
        )
    })
}

/// Returns the conclusion for a path through all certificates.
fn complete(
    certificates: &[X509Certificate<'_>],
    path: &[usize],
    is_root_known: bool,
) -> (Tone, String) {
    let amount = certificates.len();
    let is_ordered = path
        .iter()
        .enumerate()
        .all(|(place, index)| place == *index);
    let last = &certificates[path[path.len() - 1]];
    let issuer = names::short(last.issuer());
    let is_root = last.issuer().as_raw() == last.subject().as_raw();
    let mut sentences = Vec::new();
    if !is_ordered {
        let mut order: Vec<_> = path
            .iter()
            .take(LISTED_LIMIT)
            .map(|index| (index + 1).to_string())
            .collect();
        if amount > LISTED_LIMIT {
            order.push("…".to_owned());
        }
        sentences.push(format!(
            "The {amount} certificates form a chain, but their order is wrong. The correct order is {}.",
            order.join(", ")
        ));
    } else if is_root {
        sentences.push(format!(
            "The {amount} certificates form a chain up to the root certificate {issuer}."
        ));
    } else {
        sentences.push(format!("The {amount} certificates form a chain."));
    }
    if !is_root_known {
        let method = method::method(&last.signature_algorithm).name;
        sentences.push(format!(
            "The tool cannot check the signature of the root certificate with the method {method}."
        ));
    } else if is_ordered {
        sentences.push("All signatures are valid.".to_owned());
        if !is_root {
            sentences.push(format!("The next issuer is {issuer}."));
        }
    }
    let forbidden = path.iter().enumerate().skip(1).find_map(|(place, index)| {
        let is_root = is_root && place == amount - 1;
        forbidden_issuer(&certificates[*index], index + 1, is_root)
    });
    let tone = if is_ordered && is_root_known && forbidden.is_none() {
        Tone::Good
    } else {
        Tone::Caution
    };
    sentences.extend(forbidden);
    (tone, sentences.join(" "))
}

/// Returns the most important reason why the certificates form no chain.
fn broken(certificates: &[X509Certificate<'_>], issuers: &[Issuer]) -> (Tone, String) {
    let links = || issuers.iter().enumerate();
    let wrong = links().find_map(|(index, issuer)| match issuer {
        Issuer::Wrong(other) => Some((index + 1, other + 1)),
        _ => None,
    });
    if let Some((index, other)) = wrong {
        if index == other {
            let text = format!(
                "Certificate {index} has its own name as the issuer, but its signature does not belong to its own key."
            );
            return (Tone::Bad, text);
        }
        let text = format!(
            "The signature of certificate {index} does not belong to the key of certificate {other}, although the names match."
        );
        return (Tone::Bad, text);
    }
    let unknown = links().find_map(|(index, issuer)| match issuer {
        Issuer::Unknown(other) => Some((index, other + 1)),
        _ => None,
    });
    if let Some((index, other)) = unknown {
        let method = method::method(&certificates[index].signature_algorithm).name;
        let text = format!(
            "The names of certificates {} and {other} match, but the tool cannot check the method {method}.",
            index + 1
        );
        return (Tone::Caution, text);
    }
    let missing = links().find_map(|(index, issuer)| match issuer {
        Issuer::Missing => Some(index),
        _ => None,
    });
    let text = match missing {
        Some(index) => format!(
            "The certificates do not form one chain. The issuer of certificate {}, {}, is missing.",
            index + 1,
            names::short(certificates[index].issuer())
        ),
        None => {
            "The certificates do not form one chain, because they have different ends.".to_owned()
        }
    };
    (Tone::Caution, text)
}
