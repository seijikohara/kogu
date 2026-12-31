//! Addresses inside other addresses.

use std::net::{Ipv4Addr, Ipv6Addr};

use kogu_tool::Fact;

use crate::{
    address::{Family, low_32_bits},
    network::Network,
    purpose,
};

/// The first 96 bits of the addresses for NAT64 (RFC 6052).
const NAT64: u128 = 0x0064_ff9b << 96;
/// The first 16 bits of the addresses for 6to4 (RFC 3056).
const SIX_TO_FOUR: u16 = 0x2002;
/// The bits 65 to 96 of the addresses for ISATAP. The second value belongs to public IPv4
/// addresses (RFC 5214).
const ISATAP: [[u16; 2]; 2] = [[0, 0x5efe], [0x0200, 0x5efe]];

/// An address inside an IPv6 address.
pub struct Embedded {
    /// The title of the facts.
    pub title: &'static str,
    /// The address and its other values.
    pub facts: Vec<Fact>,
}

/// Returns the IPv6 addresses that contain an IPv4 address.
pub fn as_ipv6(address: Ipv4Addr) -> Vec<Fact> {
    let number = u128::from(address.to_bits());
    let six_to_four = Ipv6Addr::from_bits(u128::from(SIX_TO_FOUR) << 112 | number << 80);
    vec![
        Fact::new("IPv4-mapped", address.to_ipv6_mapped().to_string())
            .note("for IPv4 connections of an IPv6 socket"),
        Fact::new("NAT64", Ipv6Addr::from_bits(NAT64 | number).to_string())
            .note("only for public addresses"),
        Fact::new("6to4", format!("{six_to_four}/48")).note("a tunnel of RFC 3056"),
    ]
}

/// Returns the address inside an IPv6 address.
pub fn find(address: Ipv6Addr) -> Option<Embedded> {
    let groups = address.segments();
    let bits = address.to_bits();
    let last = Ipv4Addr::from_bits(low_32_bits(bits));
    let title = match groups {
        [0x2001, 0, ..] => return Some(teredo(address)),
        [0, 0, 0, 0, 0, 0xffff, ..] => "IPv4-mapped address",
        // The addresses :: and ::1 have an own purpose.
        [0, 0, 0, 0, 0, 0, ..] if bits > 1 => "IPv4-compatible address",
        [SIX_TO_FOUR, a, b, ..] => {
            let router = Ipv4Addr::from_bits(u32::from(a) << 16 | u32::from(b));
            return Some(Embedded {
                title: "6to4 address",
                facts: ipv4(router),
            });
        }
        [0x64, 0xff9b, 0, 0, 0, 0, ..] => "NAT64 address",
        [.., a, b, _, _] if ISATAP.contains(&[a, b]) => "ISATAP address",
        _ => return mac(address),
    };
    Some(Embedded {
        title,
        facts: ipv4(last),
    })
}

fn ipv4(address: Ipv4Addr) -> Vec<Fact> {
    let purpose = purpose::of(Network::new(address.into(), Family::V4.bits()));
    vec![Fact::new("IPv4 address", address.to_string()).note(purpose.name.to_lowercase())]
}

/// Reads the values of a Teredo address. RFC 4380 inverts the bits of the port and of the
/// client.
fn teredo(address: Ipv6Addr) -> Embedded {
    let bits = address.to_bits();
    let [_, _, _, _, _, port, _, _] = address.segments();
    let server = Ipv4Addr::from_bits(low_32_bits(bits >> 64));
    let mut facts = ipv4(Ipv4Addr::from_bits(!low_32_bits(bits)));
    facts.push(Fact::new("Port", (!port).to_string()).note("the UDP port of the client"));
    facts.push(Fact::new("Teredo server", server.to_string()));
    Embedded {
        title: "Teredo address",
        facts,
    }
}

/// Reads the MAC address in an interface identifier (RFC 4291, appendix A).
fn mac(address: Ipv6Addr) -> Option<Embedded> {
    let [.., a, b, c, 0xff, 0xfe, d, e, f] = address.octets() else {
        return None;
    };
    if address.is_multicast() {
        return None;
    }
    /// The bit that marks a private address. The identifier contains its inverse.
    const PRIVATE: u8 = 0x02;
    let octets = [a ^ PRIVATE, b, c, d, e, f].map(|octet| format!("{octet:02x}"));
    Some(Embedded {
        title: "Interface identifier",
        facts: vec![
            Fact::new("MAC address", octets.join(":"))
                .note("the hardware address of the network interface"),
        ],
    })
}
