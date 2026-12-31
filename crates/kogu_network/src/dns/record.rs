//! The values of the records as texts.

use hickory_proto::{
    dnssec::{PublicKey as _, rdata::DNSSECRData},
    rr::{Name, RData, rdata::svcb::SVCB},
};

/// The start of a text that proves the ownership of a domain, and the service that asks
/// for it.
const PROOFS: &[(&str, &str)] = &[
    ("adobe-idp-site-verification=", "Adobe"),
    ("apple-domain-verification=", "Apple"),
    ("atlassian-domain-verification=", "Atlassian"),
    ("docusign=", "DocuSign"),
    ("dropbox-domain-verification=", "Dropbox"),
    ("facebook-domain-verification=", "Meta"),
    ("google-site-verification=", "Google"),
    ("ms=", "Microsoft"),
    ("notion-domain-verification=", "Notion"),
    ("openai-domain-verification=", "OpenAI"),
    ("slack-domain-verification=", "Slack"),
    ("stripe-verification=", "Stripe"),
    ("webexdomainverification.", "Webex"),
    ("yandex-verification:", "Yandex"),
    ("zoom-domain-verification=", "Zoom"),
];

/// Returns a name without the point at its end.
pub fn host(name: &Name) -> String {
    let text = name.to_ascii();
    match text.strip_suffix('.') {
        Some("") | None => text,
        Some(host) => host.to_owned(),
    }
}

/// Returns the value of a record in the form of `dig`.
pub fn value(data: &RData) -> String {
    match data {
        RData::CNAME(name) => host(name),
        RData::NS(name) => host(name),
        RData::PTR(name) => host(name),
        RData::MX(mx) => format!("{} {}", mx.preference, host(&mx.exchange)),
        RData::SRV(srv) => format!(
            "{} {} {} {}",
            srv.priority,
            srv.weight,
            srv.port,
            host(&srv.target)
        ),
        RData::SOA(soa) => format!(
            "{} {} {} {} {} {} {}",
            host(&soa.mname),
            host(&soa.rname),
            soa.serial,
            soa.refresh,
            soa.retry,
            soa.expire,
            soa.minimum
        ),
        RData::HTTPS(https) => service(https),
        RData::SVCB(svcb) => service(svcb),
        // The first number is the identifier of the key.
        RData::DNSSEC(DNSSECRData::DS(ds)) => format!(
            "{} {} {} {}",
            ds.key_tag(),
            u8::from(ds.algorithm()),
            u8::from(ds.digest_type()),
            data_encoding::HEXUPPER.encode(ds.digest())
        ),
        other => other.to_string(),
    }
}

/// Returns the value of a record of the type HTTPS or SVCB.
fn service(service: &SVCB) -> String {
    let mut text = format!("{} {}", service.svc_priority, host(&service.target_name));
    for (key, value) in &service.svc_params {
        // The library ends each value with a comma.
        let value = value.to_string();
        let value = value.trim_end_matches(',').trim_matches('"');
        text.push_str(&format!(" {key}"));
        if !value.is_empty() {
            text.push_str(&format!("={value}"));
        }
    }
    text
}

/// Explains a value. The result is empty if the value needs no explanation.
pub fn meaning(name: &Name, data: &RData) -> String {
    match data {
        RData::TXT(_) => text_meaning(&host(name), &data.to_string()),
        RData::MX(mx) if mx.exchange.is_root() => "The domain receives no mail".to_owned(),
        RData::CAA(caa) => {
            let value = String::from_utf8_lossy(&caa.value);
            let authority = value.split(';').next().unwrap_or_default().trim();
            match (caa.tag.to_ascii_lowercase().as_str(), authority) {
                ("issue", "") => "No authority can issue certificates".to_owned(),
                ("issuewild", "") => "No authority can issue wildcard certificates".to_owned(),
                ("issue", _) => format!("{authority} can issue certificates"),
                ("issuewild", _) => format!("{authority} can issue wildcard certificates"),
                ("iodef", _) => "The address for reports about violations".to_owned(),
                _ => String::new(),
            }
        }
        RData::DNSSEC(DNSSECRData::DS(ds)) => {
            format!("{}, {:?}", ds.algorithm().as_str(), ds.digest_type())
        }
        RData::DNSSEC(DNSSECRData::DNSKEY(key)) => {
            let purpose = if key.secure_entry_point() {
                "Key signing key"
            } else {
                "Zone signing key"
            };
            let algorithm = key.public_key().algorithm().as_str();
            match key.calculate_key_tag() {
                Ok(tag) => format!("{purpose} {tag}, {algorithm}"),
                Err(_) => format!("{purpose}, {algorithm}"),
            }
        }
        _ => String::new(),
    }
}

/// Explains the text of a record of the type TXT.
fn text_meaning(name: &str, text: &str) -> String {
    let lower = text.trim().to_ascii_lowercase();
    let is_version = |version: &str| {
        lower
            .strip_prefix(version)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', ';']))
    };
    if is_version("v=spf1") {
        return spf(&lower);
    }
    if is_version("v=dmarc1") {
        return dmarc(&lower);
    }
    if is_version("v=dkim1") || name.to_ascii_lowercase().contains("._domainkey.") {
        return if tag(&lower, "p") == Some("") {
            "DKIM: the owner revoked the key".to_owned()
        } else {
            "DKIM: the key for the signatures of mails".to_owned()
        };
    }
    for (version, meaning) in [
        ("v=bimi1", "BIMI: the logo for mails"),
        (
            "v=stsv1",
            "MTA-STS: the domain requires encryption for mails",
        ),
        (
            "v=tlsrptv1",
            "TLS-RPT: the address for reports about encryption",
        ),
    ] {
        if is_version(version) {
            return meaning.to_owned();
        }
    }
    if let Some((_, service)) = PROOFS.iter().find(|(start, _)| lower.starts_with(start)) {
        return format!("Proof of ownership for {service}");
    }
    if name.to_ascii_lowercase().starts_with("_acme-challenge.") {
        return "Proof of ownership for a certificate (ACME)".to_owned();
    }
    let key = lower.split(['=', ':']).next().unwrap_or_default();
    if key.len() < lower.len() && (key.contains("verification") || key.contains("verify")) {
        return "Proof of ownership".to_owned();
    }
    String::new()
}

fn spf(text: &str) -> String {
    let rule = text.split_whitespace().find_map(|term| match term {
        "-all" => Some("other servers must not send mail"),
        "~all" => Some("mail of other servers is suspicious"),
        "?all" => Some("the rule for other servers is open"),
        "+all" | "all" => Some("each server can send mail"),
        _ if term.starts_with("redirect=") => Some("another domain contains the rules"),
        _ => None,
    });
    let rule = rule.unwrap_or("the rule for other servers is open");
    format!("SPF: the servers that send mail, {rule}")
}

fn dmarc(text: &str) -> String {
    let rule = match tag(text, "p") {
        Some("none") => "receivers only report wrong mails",
        Some("quarantine") => "receivers treat wrong mails as spam",
        Some("reject") => "receivers reject wrong mails",
        _ => "the policy is missing",
    };
    format!("DMARC: {rule}")
}

/// Returns the value of a tag in a list such as `v=DMARC1; p=none`.
fn tag<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    text.split(';').find_map(|part| {
        let (found, value) = part.split_once('=')?;
        (found.trim() == name).then(|| value.trim())
    })
}

#[cfg(test)]
mod tests {
    use hickory_proto::rr::{RecordType, rdata::TXT};

    use super::*;

    fn explained(name: &str, text: &str) -> String {
        let name = Name::from_ascii(name).unwrap();
        meaning(
            &name,
            &RData::TXT(TXT::try_new(std::iter::once(text.as_bytes().to_vec())).unwrap()),
        )
    }

    #[test]
    fn a_text_has_an_explanation() {
        let explained = |text| explained("example.com.", text);
        assert_eq!(
            explained("v=spf1 include:_spf.example.net ~all"),
            "SPF: the servers that send mail, mail of other servers is suspicious"
        );
        assert_eq!(
            explained("v=spf1 -all"),
            "SPF: the servers that send mail, other servers must not send mail"
        );
        assert_eq!(explained("v=spf10"), "");
        assert_eq!(
            explained("v=DMARC1; sp=none; p=reject; rua=mailto:a@example.com"),
            "DMARC: receivers reject wrong mails"
        );
        assert_eq!(
            explained("v=DKIM1; k=rsa; p="),
            "DKIM: the owner revoked the key"
        );
        assert_eq!(
            explained("google-site-verification=abc"),
            "Proof of ownership for Google"
        );
        assert_eq!(explained("MS=ms123"), "Proof of ownership for Microsoft");
        assert_eq!(explained("example-verification=abc"), "Proof of ownership");
        assert_eq!(explained("hello"), "");
        assert_eq!(explained(""), "");
    }

    #[test]
    fn the_name_explains_a_text_without_a_version() {
        assert_eq!(
            explained("a._domainkey.example.com.", "k=rsa; p=abc"),
            "DKIM: the key for the signatures of mails"
        );
        assert_eq!(
            explained("_acme-challenge.example.com.", "abc"),
            "Proof of ownership for a certificate (ACME)"
        );
    }

    /// Reads the wire format of a value.
    fn read(record: RecordType, hex: &str) -> RData {
        use hickory_proto::{rr::Record, serialize::binary::BinDecodable as _};
        let data = data_encoding::HEXLOWER.decode(hex.as_bytes()).unwrap();
        // The name is the root, the class is IN, and the time to live is zero.
        let mut bytes = vec![0];
        bytes.extend(u16::from(record).to_be_bytes());
        bytes.extend([0, 1, 0, 0, 0, 0]);
        bytes.extend(u16::try_from(data.len()).unwrap().to_be_bytes());
        bytes.extend(data);
        Record::from_bytes(&bytes).unwrap().data
    }

    #[test]
    fn a_value_has_the_form_of_dig() {
        // RFC 9460, appendix D.2, contains the bytes of `16 foo.example.org. alpn=h2,h3-19
        // ipv4hint=192.0.2.1` with more parameters.
        let https = "0010 03666f6f076578616d706c65036f726700 0001 0009 026832 0568332d3139 0004 0004 c0000201";
        assert_eq!(
            value(&read(RecordType::HTTPS, &https.replace(' ', ""))),
            "16 foo.example.org alpn=h2,h3-19 ipv4hint=192.0.2.1"
        );
        let alias = "0000 03666f6f076578616d706c6503636f6d00".replace(' ', "");
        assert_eq!(value(&read(RecordType::HTTPS, &alias)), "0 foo.example.com");

        // RFC 4509 contains the record of the type DS for dskey.example.com.
        let digest = "d4b7d520e7bb5f0f67674a0cceb1e3e0614b93c4f9e99b8383f6a1e4469da50a";
        let ds = read(RecordType::DS, &format!("ec450502{digest}"));
        assert_eq!(value(&ds), format!("60485 5 2 {}", digest.to_uppercase()));
        let root = Name::root();
        assert_eq!(meaning(&root, &ds), "RSASHA1, SHA256");

        // `0 issue "ca.example.net"`, `10 .`, and `1 2 443 a.example.com`.
        let caa = read(
            RecordType::CAA,
            "000569737375656361 2e6578616d706c652e6e6574"
                .replace(' ', "")
                .as_str(),
        );
        assert_eq!(value(&caa), "0 issue \"ca.example.net\"");
        assert_eq!(
            meaning(&root, &caa),
            "ca.example.net can issue certificates"
        );
        let mx = read(RecordType::MX, "000000");
        assert_eq!(value(&mx), "0 .");
        assert_eq!(meaning(&root, &mx), "The domain receives no mail");
        let srv = read(
            RecordType::SRV,
            "0001000201bb0161076578616d706c6503636f6d00",
        );
        assert_eq!(value(&srv), "1 2 443 a.example.com");
    }
}
