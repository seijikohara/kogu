//! The tool that finds the manufacturer of a network device.

mod mac;
mod vendor;

use kogu_tool::{
    Cell, Clip, Column, Confidence, Control, Fact, Field, Group, Info, Input, Language, Problem,
    Recognition, Report, Table, Tone, Tool, format,
};

use crate::list;
use mac::Mac;

static INFO: Info = Info {
    id: "mac-address",
    name: "MAC Address",
    summary: "Find the manufacturer of a network device",
    group: Group::Network,
    keywords: &[
        "mac",
        "oui",
        "vendor",
        "eui-64",
        "ethernet",
        "hardware address",
    ],
    icon: "ethernet-port",
    contacts: None,
};

/// The most rows of the table.
const ROW_LIMIT: usize = 100_000;
/// The longest list that the start page reads, in bytes.
const RECOGNIZED_LENGTH: usize = 64 * 1024;
/// The digits of an address with all of its zeros.
const COMPLETE_DIGITS: usize = 12;

/// Finds the manufacturer of a network device.
#[derive(Debug)]
pub struct MacAddress;

impl Tool for MacAddress {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn fields(&self, _: &Input) -> Vec<Field> {
        vec![Field::text("source", "Addresses", Language::Plain).hint("One address per line")]
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        let mut addresses = Vec::new();
        for item in list::items(input.text("source")) {
            if addresses.len() % list::CHECK_INTERVAL == 0 {
                control.check()?;
            }
            let address = Mac::parse(item.text);
            addresses.push(address.map_err(|problem| item.problem(problem, "source"))?);
        }
        match addresses.as_slice() {
            [] => Err(list::empty("MAC address", "source")),
            [address] => Ok(one(*address)),
            addresses => several(addresses, control),
        }
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Text(text) = clip else {
            return None;
        };
        if text.len() > RECOGNIZED_LENGTH {
            return None;
        }
        let mut addresses = Vec::new();
        let mut confidence = Confidence::Certain;
        for item in list::items(text) {
            addresses.push(Mac::parse(item.text).ok()?);
            // A hash can have 12 digits, and numbers can form 6 groups with short parts.
            let digits = item.text.bytes().filter(u8::is_ascii_hexdigit).count();
            if digits != COMPLETE_DIGITS || item.text.len() == COMPLETE_DIGITS {
                confidence = Confidence::Possible;
            }
        }
        let description = match addresses.as_slice() {
            [] => return None,
            [address] => match (vendor::vendor(*address), destination(*address)) {
                (Some(vendor), _) => format!("MAC address, {vendor}"),
                (None, destination) if address.is_group() => {
                    format!("MAC address for {}", lower_first(destination))
                }
                (None, _) if address.is_private() => "MAC address from software".to_owned(),
                (None, _) => "MAC address".to_owned(),
            },
            addresses => {
                let count = format::number(addresses.len() as u64);
                format!("List of {count} MAC addresses")
            }
        };
        let input = Input::new("").with("source", text);
        Some(Recognition::new(confidence, description, input))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        // RFC 9542 reserves 00-00-5E-00-53 for documentation.
        Some(Input::new(mode).with("source", "00:00:5e:00:53:01"))
    }
}

/// Returns a phrase with a small first letter, except for an abbreviation.
fn lower_first(text: &str) -> String {
    let mut characters = text.chars();
    match (characters.next(), characters.clone().next()) {
        (Some(first), Some(second)) if second.is_lowercase() => {
            format!("{}{}", first.to_ascii_lowercase(), characters.as_str())
        }
        _ => text.to_owned(),
    }
}

/// Returns which devices receive the packets for an address.
fn destination(address: Mac) -> &'static str {
    match address.0 {
        [0xff, 0xff, 0xff, 0xff, 0xff, 0xff] => "All devices",
        // RFC 1112 uses the first half of the block.
        [0x01, 0x00, 0x5e, 0x00..=0x7f, ..] => "IPv4 multicast group",
        // RFC 2464.
        [0x33, 0x33, ..] => "IPv6 multicast group",
        // IEEE 802.1Q reserves the block for protocols such as the spanning tree.
        [0x01, 0x80, 0xc2, 0x00, 0x00, ..] => "Protocols of switches",
        _ if address.is_group() => "Group of devices",
        _ => "One device",
    }
}

/// Returns who selected the address.
fn origin(address: Mac) -> &'static str {
    if address.is_group() {
        "Protocol"
    } else if address.is_private() {
        "Software"
    } else {
        "Manufacturer"
    }
}

fn one(address: Mac) -> Report {
    let mut facts = Vec::new();
    match vendor::vendor(address) {
        Some(vendor) => facts.push(Fact::new("Manufacturer", vendor)),
        None if address.is_private() || address.is_group() => {}
        None => facts.push(
            Fact::new("Manufacturer", "Unknown")
                .note("the public registry of the IEEE has no name for the prefix"),
        ),
    }
    let origin = Fact::new("Origin", origin(address));
    facts.push(if address.is_private() && !address.is_group() {
        origin.note("a random address, or an address of a virtual device")
    } else {
        origin
    });
    facts.push(Fact::new("Destination", destination(address)));
    let forms = vec![
        Fact::new("Colons", address.joined(":")),
        Fact::new("Hyphens", address.joined("-").to_uppercase()),
        Fact::new("Dots", address.dotted()),
        Fact::new("No separators", address.joined("")),
    ];
    let report = Report::new().facts("Device", facts).facts("Forms", forms);
    if address.is_group() {
        return report;
    }
    let identifier = mac::join(&address.interface_identifier(), ":");
    let ipv6 = vec![
        Fact::new("Interface identifier", identifier).note("modified EUI-64"),
        Fact::new("Link-local IPv6", address.link_local().to_string())
            .note("many systems use a random address instead"),
    ];
    report.facts("IPv6", ipv6)
}

fn several(addresses: &[Mac], control: &Control) -> Result<Report, Problem> {
    let mut rows = Vec::new();
    for (index, address) in addresses.iter().take(ROW_LIMIT).enumerate() {
        if index % list::CHECK_INTERVAL == 0 {
            control.check()?;
        }
        let is_device = !address.is_group();
        let vendor = match vendor::vendor(*address) {
            None if is_device && !address.is_private() => "Unknown",
            vendor => vendor.unwrap_or_default(),
        };
        let link_local = is_device.then(|| address.link_local().to_string());
        rows.push(vec![
            address.joined(":").into(),
            vendor.into(),
            origin(*address).into(),
            destination(*address).into(),
            Cell::from(link_local.unwrap_or_default()),
        ]);
    }
    let mut report = Report::new();
    if addresses.len() > ROW_LIMIT {
        let shown = format::number(ROW_LIMIT as u64);
        let count = format::number(addresses.len() as u64);
        let text = format!("The table shows only the first {shown} of {count} addresses.");
        report = report.note(Tone::Caution, text);
    }
    Ok(report.with(Table {
        title: "Addresses".to_owned(),
        columns: vec![
            Column::code("Address"),
            Column::new("Manufacturer"),
            Column::new("Origin"),
            Column::new("Destination"),
            Column::code("Link-local IPv6"),
        ],
        rows,
    }))
}

#[cfg(test)]
mod tests;
