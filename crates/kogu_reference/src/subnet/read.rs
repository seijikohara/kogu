//! Explains one network.

use std::net::IpAddr;

use kogu_tool::{Fact, Problem, Report, Tone};

use crate::{
    address::{self, Family},
    network::Network,
    purpose,
};

/// The most special blocks in the result.
const SHOWN_BLOCKS: usize = 6;
/// The number of host bits from which the power of two is easier to read.
const POWER_FROM: u8 = 20;

/// Explains the network in a text.
pub fn report(text: &str) -> Result<Report, Problem> {
    let (network, address) = super::source(text)?;
    let mut facts = vec![Fact::new("Network", network.to_string()).note(network.family.label())];
    if address != network.address() {
        let position = address::number(address) - network.first;
        let note = format!("the network and an offset of {}", digits(position));
        facts.push(Fact::new("Address", address.to_string()).note(note));
    }
    facts.extend(borders(network));
    let mask = network.mask();
    let hexadecimal = match network.family {
        Family::V4 => format!("0x{:08x}", address::number(mask)),
        Family::V6 => String::new(),
    };
    facts.push(Fact::new("Mask", mask.to_string()).note(hexadecimal));
    facts.push(Fact::new("Wildcard", network.wildcard().to_string()));
    let bits = network.host_bits();
    let power = if bits < POWER_FROM {
        String::new()
    } else {
        format!("2^{bits}")
    };
    facts.push(Fact::new("Addresses", size(bits)).note(power));
    facts.push(zone(network));
    Ok(super::report_of_one(text)
        .facts("Network", facts)
        .facts("Purpose", purpose(network)))
}

fn borders(network: Network) -> Vec<Fact> {
    let (first, last) = network.hosts();
    let first = Fact::new("First host", first.to_string());
    let last = Fact::new("Last host", last.to_string());
    let broadcast = network.family.address(network.last()).to_string();
    match (network.host_bits(), network.family) {
        (0, _) => vec![],
        (1, _) => vec![first, last.note("link between two routers")],
        (_, Family::V4) => vec![first, last, Fact::new("Broadcast", broadcast)],
        (_, Family::V6) => {
            let reserved = format!("{} belongs to the routers", network.address());
            vec![first.note(reserved), last]
        }
    }
}

/// Returns the zone in the DNS for the reverse lookups of a network.
fn zone(network: Network) -> Fact {
    let address = network.address();
    let step: u8 = match network.family {
        Family::V4 => 8,
        Family::V6 => 4,
    };
    let length = network.length;
    if length == network.family.bits() {
        return Fact::new("Reverse name", address::reverse_name(address));
    }
    if network.family == Family::V4 && length > 24 {
        let parent = address::zone_name(address, 24);
        let number = network.first & 0xff;
        let name = format!("{number}/{length}.{parent}");
        return Fact::new("Reverse zone", name).note("the form of RFC 2317");
    }
    let complete = length.next_multiple_of(step);
    let fact = Fact::new("Reverse zone", address::zone_name(address, complete));
    match 1u32 << (complete - length) {
        1 => fact,
        count => {
            let last = network.family.address(network.last());
            let last = address::zone_name(last, complete);
            fact.note(format!("the first of {count} zones, up to {last}"))
        }
    }
}

/// Explains the use of a network.
fn purpose(network: Network) -> Vec<Fact> {
    let mut facts = purpose::of(network).facts();
    let inside = purpose::inside(network);
    if !inside.is_empty() {
        let blocks = inside.iter().take(SHOWN_BLOCKS);
        let mut blocks: Vec<_> = blocks
            .map(|purpose| format!("{} ({})", purpose.block, purpose.name))
            .collect();
        if inside.len() > SHOWN_BLOCKS {
            blocks.push(format!("{} more", inside.len() - SHOWN_BLOCKS));
        }
        let fact = Fact::new("Special blocks inside", blocks.join(", "));
        facts.push(fact.tone(Tone::Caution));
    }
    facts
}

/// Returns the number of addresses for a number of host bits.
pub fn size(host_bits: u8) -> String {
    /// The number does not fit into 128 bits.
    const ALL: &str = "340,282,366,920,938,463,463,374,607,431,768,211,456";
    match 1u128.checked_shl(u32::from(host_bits)) {
        Some(count) => digits(count),
        None => ALL.to_owned(),
    }
}

/// Returns a number with a separator after each group of three digits.
fn digits(number: u128) -> String {
    let digits = number.to_string();
    let mut text = String::with_capacity(digits.len() * 4 / 3 + 1);
    for (index, digit) in digits.char_indices() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// Returns the address as the text of a cell. The order follows the number.
pub fn cell(address: IpAddr) -> kogu_tool::Cell {
    kogu_tool::Cell::ordered(address.to_string(), address::number(address) as f64)
}
