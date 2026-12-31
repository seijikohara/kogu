//! Checks whether certificates form a chain.

use std::collections::HashMap;

use kogu_tool::{Control, Problem, Tone};
use x509_parser::prelude::X509Certificate;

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
        if path.len() == certificates.len() {
            return Ok(complete(certificates, &path));
        }
    }
    Ok(broken(certificates, &issuers))
}

/// The certificate that signed another one.
enum Issuer {
    Found(usize),
    /// The certificate has its own name as the issuer.
    Itself,
    /// No certificate has the name of the issuer.
    Missing,
    /// The name fits, but the signature belongs to another key.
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
    if name == certificate.subject().as_raw() {
        return Issuer::Itself;
    }
    let mut result = Issuer::Missing;
    let candidates = by_name.get(name).into_iter().flatten().copied();
    for candidate in candidates.take(CANDIDATE_LIMIT) {
        if candidate == index {
            continue;
        }
        let check = method::check(
            &certificate.signature_algorithm,
            certificate.tbs_certificate.as_ref(),
            &certificate.signature_value.data,
            certificates[candidate].public_key(),
        );
        match check {
            Check::Valid => return Issuer::Found(candidate),
            Check::Wrong => result = Issuer::Wrong(candidate),
            Check::Unknown => result = Issuer::Unknown(candidate),
        }
    }
    result
}

/// Returns the conclusion for a path through all certificates.
fn complete(certificates: &[X509Certificate<'_>], path: &[usize]) -> (Tone, String) {
    let amount = certificates.len();
    let is_ordered = path
        .iter()
        .enumerate()
        .all(|(place, index)| place == *index);
    if !is_ordered {
        let mut order: Vec<_> = path
            .iter()
            .take(LISTED_LIMIT)
            .map(|index| (index + 1).to_string())
            .collect();
        if amount > LISTED_LIMIT {
            order.push("…".to_owned());
        }
        let text = format!(
            "The {amount} certificates form a chain, but their order is wrong. The correct order is {}.",
            order.join(", ")
        );
        return (Tone::Caution, text);
    }
    let last = &certificates[amount - 1];
    let issuer = names::short(last.issuer());
    let text = if last.issuer().as_raw() == last.subject().as_raw() {
        format!(
            "The {amount} certificates form a chain up to the root certificate {issuer}. All signatures are valid."
        )
    } else {
        format!(
            "The {amount} certificates form a chain. All signatures are valid. The next issuer is {issuer}."
        )
    };
    (Tone::Good, text)
}

/// Returns the most important reason why the certificates form no chain.
fn broken(certificates: &[X509Certificate<'_>], issuers: &[Issuer]) -> (Tone, String) {
    let links = || issuers.iter().enumerate();
    let wrong = links().find_map(|(index, issuer)| match issuer {
        Issuer::Wrong(other) => Some((index + 1, other + 1)),
        _ => None,
    });
    if let Some((index, other)) = wrong {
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
