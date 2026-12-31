//! The tool that looks up DNS records.

mod query;
mod record;
mod result;
mod system;
#[cfg(test)]
mod tests;

use std::net::{IpAddr, SocketAddr};

use futures_util::future::join_all;
use hickory_proto::rr::{Name, RecordType};
use kogu_tool::{
    Choice, Clip, Confidence, Control, Field, Group, Info, Input, Problem, Recognition, Report,
    Tool, Trigger,
};
use url::Url;

use crate::runtime::{self, Deadline};

static INFO: Info = Info {
    id: "dns",
    name: "DNS",
    summary: "Look up DNS records",
    group: Group::Network,
    keywords: &[
        "domain", "dig", "nslookup", "mx", "txt", "cname", "spf", "dmarc", "reverse",
    ],
    icon: "signpost",
    contacts: Some("Kogu contacts the selected name server after a click on Look up."),
};

const ALL: &str = "all";
const RECORDS: &[Choice] = &[
    Choice::new(ALL, "All common types"),
    Choice::new("A", "A"),
    Choice::new("AAAA", "AAAA"),
    Choice::new("CNAME", "CNAME"),
    Choice::new("MX", "MX"),
    Choice::new("TXT", "TXT"),
    Choice::new("NS", "NS"),
    Choice::new("SOA", "SOA"),
    Choice::new("SRV", "SRV"),
    Choice::new("CAA", "CAA"),
    Choice::new("PTR", "PTR"),
    Choice::new("HTTPS", "HTTPS"),
    Choice::new("DS", "DS"),
    Choice::new("DNSKEY", "DNSKEY"),
];
/// The types for [`ALL`]. The other types belong to names of a special form.
const COMMON: &[RecordType] = &[
    RecordType::A,
    RecordType::AAAA,
    RecordType::CNAME,
    RecordType::MX,
    RecordType::TXT,
    RecordType::NS,
    RecordType::SOA,
    RecordType::CAA,
    RecordType::HTTPS,
];
const RESOLVERS: &[Choice] = &[
    Choice::new("mac", "This Mac"),
    Choice::new("cloudflare", "Cloudflare"),
    Choice::new("google", "Google"),
    Choice::new("quad9", "Quad9"),
    Choice::new("other", "Another server"),
];
/// The usual port of a name server.
const PORT: u16 = 53;
/// The longest name, in bytes (RFC 1035).
const NAME_LIMIT: usize = 253;

/// Looks up DNS records.
#[derive(Debug)]
pub struct Dns;

impl Tool for Dns {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn fields(&self, input: &Input) -> Vec<Field> {
        let mut fields = vec![
            Field::line("source", "Name or address").hint("example.com or 192.0.2.1"),
            Field::choice("record", "Type", RECORDS),
            Field::choice("resolver", "Resolver", RESOLVERS),
        ];
        if input.choice("resolver") == "other" {
            fields.push(Field::line("server", "Server").hint("192.0.2.53 or ns1.example.com:5353"));
        }
        fields
    }

    fn trigger(&self, _: &Input) -> Trigger {
        Trigger::Request { label: "Look up" }
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        let question = Question::read(input.text("source"))?;
        let types = match input.choice("record") {
            _ if question.is_address => vec![RecordType::PTR],
            ALL => COMMON.to_vec(),
            // The names of the choices are the names of the types.
            kind => vec![kind.parse().unwrap_or(RecordType::A)],
        };
        let resolver = input.choice("resolver");
        let (server, results) = runtime::run(control, async {
            let servers = match resolver {
                "cloudflare" => fixed(["1.1.1.1", "1.0.0.1", "2606:4700:4700::1111"]),
                "google" => fixed(["8.8.8.8", "8.8.4.4", "2001:4860:4860::8888"]),
                "quad9" => fixed(["9.9.9.9", "149.112.112.112", "2620:fe::fe"]),
                "other" => other(input.text("server")).await?,
                _ => of_this_mac(&question.name).await?,
            };
            let label = servers.first().map(ToString::to_string);
            let questions = types.iter().map(|kind| {
                let servers = &servers;
                let name = &question.name;
                async move { (*kind, query::ask(servers, name, *kind).await) }
            });
            Ok((label.unwrap_or_default(), join_all(questions).await))
        })?;
        result::report(&question, &server, results)
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Text(text) = clip else {
            return None;
        };
        if text.len() > NAME_LIMIT {
            return None;
        }
        let input = Input::new("").with("source", text);
        if text.parse::<IpAddr>().is_ok() {
            let description = format!("IP address, look up the name of {text}");
            return Some(Recognition::new(Confidence::Possible, description, input));
        }
        is_domain(text).then(|| {
            let description = format!("Domain name, {text}");
            Recognition::new(Confidence::Possible, description, input)
        })
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        Some(Input::new(mode).with("source", "example.com"))
    }
}

/// Returns whether a text looks like a domain. The name of a file such as `main.rs` has the
/// same form, so the confidence stays low.
fn is_domain(text: &str) -> bool {
    let text = text.strip_suffix('.').unwrap_or(text);
    let is_label = |label: &str| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || !c.is_ascii())
    };
    let Some((_, last)) = text.rsplit_once('.') else {
        return false;
    };
    let is_top = last.chars().count() >= 2 && last.chars().all(|c| c.is_alphabetic());
    is_top && text.split('.').all(is_label)
}

/// The name of a question.
#[derive(Debug)]
struct Question {
    /// The name for the server.
    name: Name,
    /// The text of the user.
    label: String,
    /// Whether the user typed an IP address.
    is_address: bool,
}

impl Question {
    /// Reads a name, an IP address, or the host of a URL.
    fn read(text: &str) -> Result<Self, Problem> {
        let text = text.trim();
        let url = text
            .contains("://")
            .then(|| Url::parse(text).ok())
            .flatten();
        let host = url.as_ref().and_then(Url::host_str).unwrap_or(text);
        let host = host.trim_start_matches('[').trim_end_matches(']');
        if let Ok(address) = host.parse::<IpAddr>() {
            return Ok(Self {
                name: address.into(),
                label: host.to_owned(),
                is_address: true,
            });
        }
        let wrong = || {
            Problem::new(format!("\"{}\" is not a domain name.", shorten(host)))
                .hint("Type a name such as example.com, or an IP address.")
                .in_field("source")
        };
        if host.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(wrong());
        }
        let mut name = Name::from_utf8(host).map_err(|_| wrong())?;
        // The search domains of macOS do not apply, so each name is complete.
        name.set_fqdn(true);
        Ok(Self {
            name,
            label: host.trim_end_matches('.').to_owned(),
            is_address: false,
        })
    }
}

/// Returns the start of a long text.
fn shorten(text: &str) -> String {
    const LIMIT: usize = 60;
    let mut characters = text.chars();
    let mut start: String = characters.by_ref().take(LIMIT).collect();
    if characters.next().is_some() {
        start.push('…');
    }
    start
}

fn fixed(addresses: [&str; 3]) -> Vec<SocketAddr> {
    let addresses = addresses.iter().filter_map(|address| address.parse().ok());
    addresses
        .map(|ip: IpAddr| SocketAddr::new(ip, PORT))
        .collect()
}

/// Returns the servers of macOS for a name.
async fn of_this_mac(name: &Name) -> Result<Vec<SocketAddr>, Problem> {
    let mut servers = Vec::new();
    for (address, port) in system::servers(name) {
        // The function also reads an address with a network interface, such as `fe80::1%en0`.
        if let Ok(found) = tokio::net::lookup_host((address, port)).await {
            servers.extend(found);
        }
    }
    if servers.is_empty() {
        return Err(Problem::new("macOS has no name server.")
            .hint("Connect your Mac to a network, or select another resolver."));
    }
    Ok(servers)
}

/// Reads the server of the user: an address or a name, with an optional port.
async fn other(text: &str) -> Result<Vec<SocketAddr>, Problem> {
    let text = text.trim();
    if let Ok(server) = text.parse() {
        return Ok(vec![server]);
    }
    if let Ok(ip) = text.trim_matches(['[', ']']).parse() {
        return Ok(vec![SocketAddr::new(ip, PORT)]);
    }
    let (host, port) = match text.split_once(':') {
        Some((host, port)) => (host, port.parse().ok()),
        None => (text, Some(PORT)),
    };
    let wrong = || {
        Problem::new(format!("\"{}\" is not a name server.", shorten(text)))
            .hint("Type an address such as 192.0.2.53, or a name such as ns1.example.com.")
            .in_field("server")
    };
    let port = port.ok_or_else(wrong)?;
    if host.is_empty() || host.contains(|c: char| c.is_whitespace() || c == '/') {
        return Err(wrong());
    }
    let addresses = Deadline::new(query::LIMIT)
        .wait(
            &format!("find the address of {host}"),
            tokio::net::lookup_host((host, port)),
        )
        .await?;
    let addresses: Vec<_> = addresses.map(Iterator::collect).unwrap_or_default();
    if addresses.is_empty() {
        return Err(Problem::new(format!("macOS found no address for {host}."))
            .hint("Type the address of the server.")
            .in_field("server"));
    }
    Ok(addresses)
}
