//! The extensions of certificates, requests, and revocation lists.

use kogu_tool::{Tone, Tree, TreeNode, format};
use x509_parser::{
    asn1_rs::Oid,
    prelude::{
        DistributionPointName, ExtendedKeyUsage, GeneralName, KeyUsage, NameConstraints,
        ParsedExtension, X509Extension,
    },
};

use super::names;
use crate::{bytes, clock::Clock};

/// The number of bytes that the tree shows of an unknown extension.
const BYTES_SHOWN: usize = 256;

/// Returns the extensions as a tree, or `None` if there is no extension.
pub fn tree(title: &str, extensions: &[X509Extension<'_>], clock: &Clock) -> Option<Tree> {
    if extensions.is_empty() {
        return None;
    }
    let roots = extensions
        .iter()
        .map(|extension| {
            let id = extension.oid.to_id_string();
            let detail = if extension.critical { "Critical" } else { "" };
            let children = children(extension, clock);
            TreeNode {
                label: name(&id).map_or(id, str::to_owned),
                detail: detail.to_owned(),
                children,
                ..TreeNode::default()
            }
        })
        .collect();
    Some(Tree {
        title: title.to_owned(),
        roots,
    })
}

/// Returns the names of the hosts in the subject alternative names.
pub fn host_names<'a>(extensions: impl Iterator<Item = &'a ParsedExtension<'a>>) -> Vec<String> {
    let mut hosts = Vec::new();
    for extension in extensions {
        if let ParsedExtension::SubjectAlternativeName(names) = extension {
            for name in &names.general_names {
                if matches!(name, GeneralName::DNSName(_) | GeneralName::IPAddress(_)) {
                    hosts.push(names::general(name).1);
                }
            }
        }
    }
    hosts
}

fn name(id: &str) -> Option<&'static str> {
    Some(match id {
        "2.5.29.9" => "Subject directory attributes",
        "2.5.29.14" => "Subject key identifier",
        "2.5.29.15" => "Key usage",
        "2.5.29.17" => "Subject alternative names",
        "2.5.29.18" => "Issuer alternative names",
        "2.5.29.19" => "Basic constraints",
        "2.5.29.20" => "CRL number",
        "2.5.29.21" => "Reason",
        "2.5.29.24" => "Invalidity date",
        "2.5.29.27" => "Delta CRL indicator",
        "2.5.29.28" => "Issuing distribution point",
        "2.5.29.30" => "Name constraints",
        "2.5.29.31" => "CRL distribution points",
        "2.5.29.32" => "Certificate policies",
        "2.5.29.33" => "Policy mappings",
        "2.5.29.35" => "Authority key identifier",
        "2.5.29.36" => "Policy constraints",
        "2.5.29.37" => "Purposes",
        "2.5.29.46" => "Freshest CRL",
        "2.5.29.54" => "Inhibit any policy",
        "1.3.6.1.5.5.7.1.1" => "Authority information access",
        "1.3.6.1.5.5.7.1.3" => "Qualified certificate statements",
        "1.3.6.1.5.5.7.1.11" => "Subject information access",
        "1.3.6.1.5.5.7.1.24" => "TLS feature",
        "1.3.6.1.4.1.11129.2.4.2" => "Signed certificate timestamps",
        "1.3.6.1.4.1.11129.2.4.3" => "Certificate transparency poison",
        "2.16.840.1.113730.1.1" => "Netscape certificate type",
        "2.16.840.1.113730.1.13" => "Netscape comment",
        _ => return None,
    })
}

fn leaf(label: impl Into<String>, detail: impl Into<String>) -> TreeNode {
    TreeNode {
        label: label.into(),
        detail: detail.into(),
        ..TreeNode::default()
    }
}

fn general(name: &GeneralName<'_>) -> TreeNode {
    let (kind, value) = names::general(name);
    leaf(kind, value)
}

fn all_general(names: &[GeneralName<'_>]) -> Vec<TreeNode> {
    names.iter().map(general).collect()
}

fn labels(texts: Vec<String>) -> Vec<TreeNode> {
    texts.into_iter().map(|text| leaf(text, "")).collect()
}

fn children(extension: &X509Extension<'_>, clock: &Clock) -> Vec<TreeNode> {
    let yes_or_no = |is_true| if is_true { "Yes" } else { "No" };
    match extension.parsed_extension() {
        ParsedExtension::SubjectKeyIdentifier(key) => {
            vec![leaf(bytes::hex_with_colons(key.0), "")]
        }
        ParsedExtension::AuthorityKeyIdentifier(authority) => {
            let mut nodes = Vec::new();
            if let Some(key) = &authority.key_identifier {
                nodes.push(leaf(bytes::hex_with_colons(key.0), ""));
            }
            nodes.extend(
                authority
                    .authority_cert_issuer
                    .iter()
                    .flat_map(|names| all_general(names)),
            );
            if let Some(serial) = authority.authority_cert_serial {
                nodes.push(leaf("Serial number", bytes::hex_with_colons(serial)));
            }
            nodes
        }
        ParsedExtension::KeyUsage(usage) => labels(key_usage(usage)),
        ParsedExtension::ExtendedKeyUsage(usage) => labels(purposes(usage)),
        ParsedExtension::SubjectAlternativeName(names) => all_general(&names.general_names),
        ParsedExtension::IssuerAlternativeName(names) => all_general(&names.general_names),
        ParsedExtension::BasicConstraints(constraints) => {
            let mut nodes = vec![leaf("Certificate authority", yes_or_no(constraints.ca))];
            if let Some(length) = constraints.path_len_constraint {
                nodes.push(leaf("Path length", length.to_string()));
            }
            nodes
        }
        ParsedExtension::NameConstraints(constraints) => name_constraints(constraints),
        ParsedExtension::CertificatePolicies(policies) => policies
            .iter()
            .map(|policy| leaf(policy.policy_id.to_id_string(), ""))
            .collect(),
        ParsedExtension::PolicyMappings(mappings) => mappings
            .mappings
            .iter()
            .map(|mapping| {
                leaf(
                    mapping.issuer_domain_policy.to_id_string(),
                    mapping.subject_domain_policy.to_id_string(),
                )
            })
            .collect(),
        ParsedExtension::PolicyConstraints(constraints) => {
            let values = [
                (
                    "Require explicit policy",
                    constraints.require_explicit_policy,
                ),
                ("Inhibit policy mapping", constraints.inhibit_policy_mapping),
            ];
            let values = values.into_iter();
            values
                .filter_map(|(name, value)| Some(leaf(name, value?.to_string())))
                .collect()
        }
        ParsedExtension::InhibitAnyPolicy(policy) => {
            vec![leaf("Skipped certificates", policy.skip_certs.to_string())]
        }
        ParsedExtension::CRLDistributionPoints(points) => points
            .iter()
            .filter_map(|point| point.distribution_point.as_ref())
            .flat_map(distribution_point)
            .collect(),
        ParsedExtension::IssuingDistributionPoint(point) => {
            let mut nodes: Vec<_> = point
                .distribution_point
                .iter()
                .flat_map(distribution_point)
                .collect();
            let limits = [
                ("Only user certificates", point.only_contains_user_certs),
                ("Only authority certificates", point.only_contains_ca_certs),
                (
                    "Only attribute certificates",
                    point.only_contains_attribute_certs,
                ),
                ("Indirect list", point.indirect_crl),
            ];
            let limits = limits.into_iter().filter(|(_, is_on)| *is_on);
            nodes.extend(limits.map(|(name, _)| leaf(name, "")));
            nodes
        }
        ParsedExtension::AuthorityInfoAccess(access) => access
            .iter()
            .map(|access| access_point(&access.access_method, &access.access_location))
            .collect(),
        ParsedExtension::SubjectInfoAccess(access) => access
            .iter()
            .map(|access| access_point(&access.access_method, &access.access_location))
            .collect(),
        ParsedExtension::NSCertType(kind) => vec![leaf(kind.to_string(), "")],
        ParsedExtension::NsCertComment(comment) => vec![leaf(*comment, "")],
        ParsedExtension::CRLNumber(number) => vec![leaf(number.to_string(), "")],
        ParsedExtension::ReasonCode(reason) => vec![leaf(reason_text(reason.0), "")],
        ParsedExtension::InvalidityDate(time) => {
            let time = time.timestamp();
            let text = clock.date_time(time).unwrap_or_else(|| time.to_string());
            vec![leaf(text, clock.distance(time))]
        }
        ParsedExtension::SCT(timestamps) => timestamps
            .iter()
            .map(|timestamp| {
                // RFC 6962, 3.2: the time has milliseconds.
                let second = i64::try_from(timestamp.timestamp / 1000).unwrap_or(i64::MAX);
                let time = clock.date_time(second);
                let log = bytes::hex_with_colons(timestamp.id.key_id);
                leaf(
                    time.unwrap_or_else(|| second.to_string()),
                    format!("Log {log}"),
                )
            })
            .collect(),
        ParsedExtension::ParseError { .. } => {
            let mut nodes = vec![TreeNode {
                tone: Tone::Bad,
                ..leaf("The value is damaged", "")
            }];
            nodes.extend(raw(extension.value));
            nodes
        }
        _ => raw(extension.value),
    }
}

/// Returns the first bytes of a value that the tool does not know.
fn raw(value: &[u8]) -> Vec<TreeNode> {
    let shown = &value[..value.len().min(BYTES_SHOWN)];
    let detail = format::count(value.len(), "byte");
    vec![leaf(bytes::hex_with_colons(shown), detail)]
}

fn distribution_point(point: &DistributionPointName<'_>) -> Vec<TreeNode> {
    match point {
        DistributionPointName::FullName(names) => all_general(names),
        DistributionPointName::NameRelativeToCRLIssuer(_) => {
            vec![leaf("Name", "relative to the issuer")]
        }
    }
}

fn access_point(method: &Oid<'_>, location: &GeneralName<'_>) -> TreeNode {
    let id = method.to_id_string();
    let method = match id.as_str() {
        "1.3.6.1.5.5.7.48.1" => "OCSP",
        "1.3.6.1.5.5.7.48.2" => "Certificate of the issuer",
        "1.3.6.1.5.5.7.48.3" => "Time stamping",
        "1.3.6.1.5.5.7.48.5" => "Repository",
        id => id,
    };
    leaf(method, names::general(location).1)
}

fn name_constraints(constraints: &NameConstraints<'_>) -> Vec<TreeNode> {
    let permitted = constraints.permitted_subtrees.iter().flatten();
    let excluded = constraints.excluded_subtrees.iter().flatten();
    permitted
        .map(|tree| ("Permitted", tree))
        .chain(excluded.map(|tree| ("Excluded", tree)))
        .map(|(kind, tree)| {
            let (name, value) = names::general(&tree.base);
            leaf(format!("{kind} {name}"), value)
        })
        .collect()
}

/// Returns the permitted uses of the key.
pub fn key_usage(usage: &KeyUsage) -> Vec<String> {
    let usages = [
        (usage.digital_signature(), "Digital signature"),
        (usage.non_repudiation(), "Non-repudiation"),
        (usage.key_encipherment(), "Key encipherment"),
        (usage.data_encipherment(), "Data encipherment"),
        (usage.key_agreement(), "Key agreement"),
        (usage.key_cert_sign(), "Certificate signature"),
        (usage.crl_sign(), "CRL signature"),
        (usage.encipher_only(), "Encipher only"),
        (usage.decipher_only(), "Decipher only"),
    ];
    let usages = usages.into_iter().filter(|(is_on, _)| *is_on);
    usages.map(|(_, name)| name.to_owned()).collect()
}

/// Returns the purposes of the extended key usage.
pub fn purposes(usage: &ExtendedKeyUsage<'_>) -> Vec<String> {
    let purposes = [
        (usage.any, "Any purpose"),
        (usage.server_auth, "Server authentication"),
        (usage.client_auth, "Client authentication"),
        (usage.code_signing, "Code signing"),
        (usage.email_protection, "Email protection"),
        (usage.time_stamping, "Time stamping"),
        (usage.ocsp_signing, "OCSP signing"),
    ];
    let purposes = purposes.into_iter().filter(|(is_on, _)| *is_on);
    let other = usage.other.iter().map(Oid::to_id_string);
    purposes
        .map(|(_, name)| name.to_owned())
        .chain(other)
        .collect()
}

/// Returns the reason of a revocation. RFC 5280, 5.3.1 defines the numbers.
pub fn reason_text(reason: u8) -> String {
    let text = match reason {
        0 => "Unspecified",
        1 => "Key compromise",
        2 => "Authority compromise",
        3 => "Affiliation changed",
        4 => "Superseded",
        5 => "Cessation of operation",
        6 => "Certificate hold",
        8 => "Removed from the list",
        9 => "Privilege withdrawn",
        10 => "Attribute authority compromise",
        _ => return format!("Reason {reason}"),
    };
    text.to_owned()
}
