//! The tool that converts IP addresses and explains their purpose.

mod embedded;
mod read;

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use kogu_tool::{
    Clip, Confidence, Control, Fact, Field, Group, Info, Input, Problem, Recognition, Report, Tone,
    Tool,
};

use crate::{
    address::{self, Family},
    network::{Network, move_place},
    purpose,
};

static INFO: Info = Info {
    id: "ip-address",
    name: "IP Address",
    summary: "Convert IP addresses, and explain their purpose",
    group: Group::Network,
    keywords: &[
        "ipv4",
        "ipv6",
        "decimal",
        "hexadecimal",
        "nat64",
        "6to4",
        "reverse dns",
        "ptr",
        "in-addr.arpa",
    ],
    icon: "map-pin",
    contacts: None,
};

/// The longest text that the start page reads. A reverse name has at most 73 bytes, and a
/// zone is the short name of a network interface.
const RECOGNIZED_LENGTH: usize = 80;

/// Converts IP addresses and explains their purpose.
#[derive(Debug)]
pub struct IpAddress;

impl Tool for IpAddress {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn fields(&self, _: &Input) -> Vec<Field> {
        vec![
            Field::line("source", "Address")
                .hint("192.0.2.10")
                .help("Type an address, a number, or a reverse name."),
        ]
    }

    fn run(&self, input: &Input, _: &Control) -> Result<Report, Problem> {
        let source = input.text("source");
        let text = source.trim();
        let start = source.len() - source.trim_start().len();
        let reading =
            read::read(text).map_err(|problem| move_place(problem, start).in_field("source"))?;
        Ok(report(&reading))
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Text(text) = clip else {
            return None;
        };
        if text.len() > RECOGNIZED_LENGTH {
            return None;
        }
        let description = if let Some(address) = address::from_reverse_name(text) {
            format!("Reverse name of {address}")
        } else {
            let (address, _) = read::usual(text)?;
            let purpose = purpose::of(Network::new(address, u8::MAX)).name;
            let family = Family::of(address).label();
            format!("{family} address, {}", purpose.to_lowercase())
        };
        let input = Input::new("").with("source", text);
        Some(Recognition::new(Confidence::Likely, description, input))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        Some(Input::new(mode).with("source", "2001:db8::200:5efe:c000:20a"))
    }
}

fn report(reading: &read::Reading) -> Report {
    let address = reading.address;
    let mut report = Report::new();
    if let Some(warning) = &reading.warning {
        report = report.note(Tone::Caution, warning.as_str());
    }
    let family = Family::of(address).label();
    let mut facts = vec![Fact::new("Address", address.to_string()).note(family)];
    if let Some(decimal) = reading.with_decimal_numbers {
        facts.push(Fact::new("With decimal numbers", decimal.to_string()).tone(Tone::Caution));
    }
    if let Some(zone) = &reading.zone {
        let fact = Fact::new("Zone", zone.as_str());
        facts.push(fact.note("the network interface of the computer"));
    }
    match address {
        IpAddr::V4(address) => facts.extend(forms_v4(address)),
        IpAddr::V6(address) => facts.extend(forms_v6(address)),
    }
    facts.push(Fact::new("Reverse name", address::reverse_name(address)));
    report = report.facts("Address", facts);
    let purpose = purpose::of(Network::new(address, u8::MAX));
    report = report.facts("Purpose", purpose.facts());
    match address {
        IpAddr::V4(address) => report.facts("As IPv6", embedded::as_ipv6(address)),
        IpAddr::V6(address) => match embedded::find(address) {
            Some(embedded) => report.facts(embedded.title, embedded.facts),
            None => report,
        },
    }
}

fn forms_v4(address: Ipv4Addr) -> Vec<Fact> {
    let number = address.to_bits();
    let binary = address.octets().map(|octet| format!("{octet:08b}"));
    vec![
        Fact::new("Decimal", number.to_string()),
        Fact::new("Hexadecimal", format!("0x{number:08x}")),
        Fact::new("Octal", format!("0{number:o}")),
        Fact::new("Binary", binary.join(".")),
    ]
}

fn forms_v6(address: Ipv6Addr) -> Vec<Fact> {
    let number = address.to_bits();
    let groups = address.segments();
    vec![
        Fact::new(
            "Full form",
            groups.map(|group| format!("{group:04x}")).join(":"),
        ),
        Fact::new("Decimal", number.to_string()),
        Fact::new("Hexadecimal", format!("0x{number:032x}")),
        Fact::new(
            "Binary",
            groups.map(|group| format!("{group:016b}")).join(":"),
        ),
    ]
}

#[cfg(test)]
mod tests;
