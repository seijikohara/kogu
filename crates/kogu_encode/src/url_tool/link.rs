//! The parts of a URL.

use std::ops::Range;

use url::Url;

use crate::percent;

/// The names of query parameters that only identify a click or a campaign.
const TRACKERS: &[&str] = &[
    "_ga",
    "_gl",
    "_hsenc",
    "_hsmi",
    "_openstat",
    "dclid",
    "fbclid",
    "gbraid",
    "gclid",
    "gclsrc",
    "igsh",
    "igshid",
    "li_fat_id",
    "mc_cid",
    "mc_eid",
    "mkt_tok",
    "msclkid",
    "oly_anon_id",
    "oly_enc_id",
    "srsltid",
    "ttclid",
    "twclid",
    "vero_id",
    "wbraid",
    "wickedid",
    "yclid",
];
const TRACKER_START: &str = "utm_";

/// A query parameter.
#[derive(Debug, PartialEq, Eq)]
pub struct Parameter {
    /// The decoded name.
    pub name: String,
    /// The decoded value.
    pub value: String,
    /// Whether the parameter only identifies a click or a campaign.
    pub is_tracker: bool,
}

/// A URL in a text.
#[derive(Debug)]
pub struct Link {
    /// The URL.
    pub url: Url,
    /// Whether the text had no scheme, so that the URL has the scheme `https`.
    pub has_new_scheme: bool,
}

impl Link {
    /// Reads a URL. A host without a scheme is also a URL. The function returns `None` for
    /// another text.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let new = |url| Self {
            url,
            has_new_scheme: false,
        };
        if let Ok(url) = Url::parse(text) {
            // `example.com:80` looks like a URL with the scheme `example.com`.
            let is_host = !text.contains("://")
                && (url.scheme().contains('.') || url.scheme() == "localhost");
            if !is_host {
                return Some(new(url));
            }
        }
        let host = text.strip_prefix("//").unwrap_or(text);
        let name = host.split(['/', '?', '#', ':']).next()?;
        let is_host = name == "localhost" || name.trim_matches('.').contains('.');
        if !is_host || text.contains("://") {
            return None;
        }
        let url = Url::parse(&format!("https://{host}")).ok()?;
        Some(Self {
            has_new_scheme: true,
            ..new(url)
        })
    }

    /// Returns the host with all characters of its language.
    pub fn host(&self) -> Option<String> {
        let host = self.url.host_str()?;
        Some(idna::domain_to_unicode(host).0)
    }

    /// Returns the query parameters.
    pub fn parameters(&self) -> Vec<Parameter> {
        self.pairs().map(|(_, parameter)| parameter).collect()
    }

    /// Returns the URL without the parameters that only identify a click or a campaign.
    /// All other parameters keep their encoding.
    pub fn without_trackers(&self) -> Url {
        let mut url = self.url.clone();
        let kept: Vec<_> = self
            .pairs()
            .filter(|(_, parameter)| !parameter.is_tracker)
            .map(|(pair, _)| pair)
            .collect();
        let query = kept.join("&");
        url.set_query((!query.is_empty()).then_some(query.as_str()));
        url
    }

    /// Returns the encoded text and the values of each parameter.
    fn pairs(&self) -> impl Iterator<Item = (&str, Parameter)> {
        let pairs = self.url.query().unwrap_or_default().split('&');
        pairs.filter(|pair| !pair.is_empty()).map(|pair| {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            let name = readable(name, true);
            let lowercase = name.to_ascii_lowercase();
            let is_tracker =
                lowercase.starts_with(TRACKER_START) || TRACKERS.contains(&lowercase.as_str());
            let parameter = Parameter {
                name,
                value: readable(value, true),
                is_tracker,
            };
            (pair, parameter)
        })
    }
}

/// Decodes a part of a URL. Bytes that are not UTF-8 stay encoded.
pub fn readable(text: &str, plus_is_space: bool) -> String {
    let decoded = percent::decode(text, plus_is_space).bytes;
    String::from_utf8(decoded).unwrap_or_else(|_| text.to_owned())
}

/// Encodes the characters that a complete URL cannot contain. The structure and the
/// present escapes stay, and an international host gets its ASCII form.
pub fn encode_complete(text: &str) -> String {
    let is_kept = |byte: u8| is_unreserved(byte) || b":/?#[]@!$&'()*+,;=".contains(&byte);
    let encode = |text: &str| percent::encode(text, true, is_kept);
    let Some(host) = host_range(text).filter(|range| !text[range.clone()].is_ascii()) else {
        return encode(text);
    };
    let Ok(ascii) = idna::domain_to_ascii(&text[host.clone()]) else {
        return encode(text);
    };
    format!(
        "{}{ascii}{}",
        encode(&text[..host.start]),
        encode(&text[host.end..])
    )
}

/// Returns the position of the host without the user and the port.
fn host_range(text: &str) -> Option<Range<usize>> {
    let start = text.find("://")? + 3;
    let end = text[start..]
        .find(['/', '?', '#', '\\'])
        .map_or(text.len(), |index| start + index);
    let start = text[start..end]
        .rfind('@')
        .map_or(start, |index| start + index + 1);
    let end = text[start..end]
        .find(':')
        .map_or(end, |index| start + index);
    Some(start..end)
}

/// Returns whether RFC 3986 allows the byte in all parts of a URL.
pub fn is_unreserved(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"-._~".contains(&byte)
}
