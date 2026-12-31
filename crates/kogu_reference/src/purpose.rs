//! The purposes of IP addresses.
//!
//! The entries follow the special-purpose registries of the IANA for IPv4 and IPv6
//! (RFC 6890), and the registries for multicast addresses.

use std::sync::LazyLock;

use kogu_tool::Fact;

use crate::{address::Family, network::Network};

use Reach::{Internet, Local, Undefined};

/// Which computers can contact an address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// Packets can travel through the internet.
    Internet,
    /// Packets stay in a computer, a link, or a private network.
    Local,
    /// The registry does not define the reach.
    Undefined,
}

impl Reach {
    /// Returns a text for the user.
    pub fn label(self) -> &'static str {
        match self {
            Self::Internet => "Public internet",
            Self::Local => "Not on the public internet",
            Self::Undefined => "Not defined",
        }
    }
}

/// The purpose of a block of addresses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Purpose {
    /// The addresses in CIDR notation.
    pub block: &'static str,
    /// A short name.
    pub name: &'static str,
    /// The use of the addresses, as a complete sentence.
    pub detail: &'static str,
    /// The document that defines the block.
    pub source: &'static str,
    /// Which computers can contact the addresses.
    pub reach: Reach,
}

impl Purpose {
    /// Returns the values for the result of a tool.
    pub fn facts(&self) -> Vec<Fact> {
        let mut facts = vec![
            Fact::new("Purpose", self.name).note(self.detail),
            Fact::new("Block", self.block).note(self.source),
        ];
        if self.reach != Undefined {
            facts.push(Fact::new("Reach", self.reach.label()));
        }
        facts
    }
}

const fn entry(
    block: &'static str,
    name: &'static str,
    detail: &'static str,
    source: &'static str,
    reach: Reach,
) -> Purpose {
    Purpose {
        block,
        name,
        detail,
        source,
        reach,
    }
}

const PUBLIC_V4: Purpose = entry(
    "0.0.0.0/0",
    "Public",
    "The addresses belong to organizations on the internet.",
    "RFC 7020",
    Internet,
);
/// The addresses outside `2000::/3`.
const RESERVED_V6: Purpose = entry(
    "::/0",
    "Reserved",
    "The IETF has not assigned the addresses.",
    "RFC 4291",
    Local,
);

const V4: &[Purpose] = &[
    entry(
        "0.0.0.0/8",
        "This network",
        "A computer uses the addresses only as a source.",
        "RFC 791",
        Local,
    ),
    entry(
        "0.0.0.0/32",
        "Unspecified",
        "A server that listens on the address accepts connections on all interfaces.",
        "RFC 1122",
        Local,
    ),
    entry(
        "10.0.0.0/8",
        "Private",
        "Any organization can use the addresses in its own network.",
        "RFC 1918",
        Local,
    ),
    entry(
        "100.64.0.0/10",
        "Shared",
        "Internet providers use the addresses behind a carrier-grade NAT.",
        "RFC 6598",
        Local,
    ),
    entry(
        "127.0.0.0/8",
        "Loopback",
        "The packets stay in the computer.",
        "RFC 1122",
        Local,
    ),
    entry(
        "169.254.0.0/16",
        "Link-local",
        "A computer selects an address without a DHCP server.",
        "RFC 3927",
        Local,
    ),
    entry(
        "172.16.0.0/12",
        "Private",
        "Any organization can use the addresses in its own network.",
        "RFC 1918",
        Local,
    ),
    entry(
        "192.0.0.0/24",
        "IETF protocols",
        "The IETF assigns the addresses to protocols.",
        "RFC 6890",
        Local,
    ),
    entry(
        "192.0.0.0/29",
        "IPv4 over IPv6",
        "Computers with DS-Lite or 464XLAT use the addresses.",
        "RFC 7335",
        Local,
    ),
    entry(
        "192.0.0.8/32",
        "Dummy",
        "Routers without an IPv4 address use the address as a source of ICMP messages.",
        "RFC 7600",
        Local,
    ),
    entry(
        "192.0.0.9/32",
        "Port control anycast",
        "Computers find the nearest server of the Port Control Protocol.",
        "RFC 7723",
        Internet,
    ),
    entry(
        "192.0.0.10/32",
        "TURN anycast",
        "Computers find the nearest TURN server.",
        "RFC 8155",
        Internet,
    ),
    entry(
        "192.0.0.170/31",
        "NAT64 discovery",
        "Computers find the prefix of NAT64 with the name ipv4only.arpa.",
        "RFC 8880",
        Local,
    ),
    entry(
        "192.0.2.0/24",
        "Documentation",
        "The addresses are for examples. The name is TEST-NET-1.",
        "RFC 5737",
        Local,
    ),
    entry(
        "192.31.196.0/24",
        "AS112",
        "Name servers answer reverse lookups of private addresses.",
        "RFC 7535",
        Internet,
    ),
    entry(
        "192.52.193.0/24",
        "Multicast tunnels",
        "Relays transport multicast packets through other networks.",
        "RFC 7450",
        Internet,
    ),
    entry(
        "192.88.99.0/24",
        "Former 6to4 relay",
        "The use of the addresses is obsolete.",
        "RFC 7526",
        Undefined,
    ),
    entry(
        "192.168.0.0/16",
        "Private",
        "Any organization can use the addresses in its own network.",
        "RFC 1918",
        Local,
    ),
    entry(
        "192.175.48.0/24",
        "AS112",
        "Name servers answer reverse lookups of private addresses.",
        "RFC 7534",
        Internet,
    ),
    entry(
        "198.18.0.0/15",
        "Benchmark",
        "The addresses are for performance tests of network devices.",
        "RFC 2544",
        Local,
    ),
    entry(
        "198.51.100.0/24",
        "Documentation",
        "The addresses are for examples. The name is TEST-NET-2.",
        "RFC 5737",
        Local,
    ),
    entry(
        "203.0.113.0/24",
        "Documentation",
        "The addresses are for examples. The name is TEST-NET-3.",
        "RFC 5737",
        Local,
    ),
    entry(
        "224.0.0.0/4",
        "Multicast",
        "A packet reaches all computers of a group.",
        "RFC 5771",
        Undefined,
    ),
    entry(
        "224.0.0.0/24",
        "Link multicast",
        "Protocols of routers and devices use the addresses inside a link.",
        "RFC 5771",
        Local,
    ),
    entry(
        "232.0.0.0/8",
        "Multicast from one source",
        "A computer selects the group and the source.",
        "RFC 4607",
        Undefined,
    ),
    entry(
        "239.0.0.0/8",
        "Private multicast",
        "Any organization can use the groups in its own network.",
        "RFC 2365",
        Local,
    ),
    entry(
        "240.0.0.0/4",
        "Reserved",
        "Most systems reject the addresses.",
        "RFC 1112",
        Local,
    ),
    entry(
        "255.255.255.255/32",
        "Broadcast",
        "A packet reaches all computers of the link.",
        "RFC 919",
        Local,
    ),
];

const V6: &[Purpose] = &[
    entry(
        "::/96",
        "IPv4-compatible",
        "The form is obsolete. The last 32 bits are an IPv4 address.",
        "RFC 4291",
        Local,
    ),
    entry(
        "::/128",
        "Unspecified",
        "A server that listens on the address accepts connections on all interfaces.",
        "RFC 4291",
        Local,
    ),
    entry(
        "::1/128",
        "Loopback",
        "The packets stay in the computer.",
        "RFC 4291",
        Local,
    ),
    entry(
        "::ffff:0:0/96",
        "IPv4-mapped",
        "Programs use the form for an IPv4 address in an IPv6 socket.",
        "RFC 4291",
        Local,
    ),
    entry(
        "64:ff9b::/96",
        "NAT64",
        "A translator sends the packets to an IPv4 address.",
        "RFC 6052",
        Internet,
    ),
    entry(
        "64:ff9b:1::/48",
        "Private NAT64",
        "A translator of an organization sends the packets to an IPv4 address.",
        "RFC 8215",
        Local,
    ),
    entry(
        "100::/64",
        "Discard",
        "Routers delete the packets.",
        "RFC 6666",
        Local,
    ),
    entry(
        "100:0:0:1::/64",
        "Dummy",
        "A router uses the addresses if a real address is not available.",
        "RFC 9780",
        Local,
    ),
    entry(
        "2000::/3",
        "Public",
        "The addresses belong to organizations on the internet.",
        "RFC 4291",
        Internet,
    ),
    entry(
        "2001::/23",
        "IETF protocols",
        "The IETF assigns the addresses to protocols.",
        "RFC 2928",
        Local,
    ),
    entry(
        "2001::/32",
        "Teredo",
        "A tunnel transports IPv6 packets inside IPv4 packets.",
        "RFC 4380",
        Undefined,
    ),
    entry(
        "2001:1::1/128",
        "Port control anycast",
        "Computers find the nearest server of the Port Control Protocol.",
        "RFC 7723",
        Internet,
    ),
    entry(
        "2001:1::2/128",
        "TURN anycast",
        "Computers find the nearest TURN server.",
        "RFC 8155",
        Internet,
    ),
    entry(
        "2001:1::3/128",
        "Service registration anycast",
        "Devices find the nearest server for DNS service discovery.",
        "RFC 9665",
        Internet,
    ),
    entry(
        "2001:2::/48",
        "Benchmark",
        "The addresses are for performance tests of network devices.",
        "RFC 5180",
        Local,
    ),
    entry(
        "2001:3::/32",
        "Multicast tunnels",
        "Relays transport multicast packets through other networks.",
        "RFC 7450",
        Internet,
    ),
    entry(
        "2001:4:112::/48",
        "AS112",
        "Name servers answer reverse lookups of private addresses.",
        "RFC 7535",
        Internet,
    ),
    entry(
        "2001:10::/28",
        "Former ORCHID",
        "The use of the addresses is obsolete.",
        "RFC 4843",
        Undefined,
    ),
    entry(
        "2001:20::/28",
        "ORCHIDv2",
        "The value identifies a cryptographic key, and not a place in a network.",
        "RFC 7343",
        Internet,
    ),
    entry(
        "2001:30::/28",
        "Drone identification",
        "The value identifies a drone.",
        "RFC 9374",
        Internet,
    ),
    entry(
        "2001:db8::/32",
        "Documentation",
        "The addresses are for examples.",
        "RFC 3849",
        Local,
    ),
    entry(
        "2002::/16",
        "6to4",
        "The bits 17 to 48 are the IPv4 address of a router.",
        "RFC 3056",
        Undefined,
    ),
    entry(
        "2620:4f:8000::/48",
        "AS112",
        "Name servers answer reverse lookups of private addresses.",
        "RFC 7534",
        Internet,
    ),
    entry(
        "3fff::/20",
        "Documentation",
        "The addresses are for examples of large networks.",
        "RFC 9637",
        Local,
    ),
    entry(
        "5f00::/16",
        "Segment routing",
        "The value identifies a step on the path of a packet.",
        "RFC 9602",
        Local,
    ),
    entry(
        "fc00::/7",
        "Private",
        "Any organization can use the addresses in its own network.",
        "RFC 4193",
        Local,
    ),
    entry(
        "fe80::/10",
        "Link-local",
        "The address works only inside a link.",
        "RFC 4291",
        Local,
    ),
    entry(
        "fec0::/10",
        "Former site-local",
        "The use of the addresses is obsolete.",
        "RFC 3879",
        Local,
    ),
    entry(
        "ff00::/8",
        "Multicast",
        "A packet reaches all computers of a group.",
        "RFC 4291",
        Undefined,
    ),
    entry(
        "ff02::/16",
        "Link multicast",
        "A packet reaches all computers of a group inside the link.",
        "RFC 4291",
        Local,
    ),
];

/// The entries with their blocks.
static BLOCKS: LazyLock<Vec<(Network, Purpose)>> = LazyLock::new(|| {
    let read = |purpose: &Purpose| Some((Network::parse(purpose.block).ok()?, *purpose));
    V4.iter().chain(V6).filter_map(read).collect()
});

/// Returns the purpose of the smallest block that contains all addresses of a network.
pub fn of(network: Network) -> Purpose {
    let blocks = BLOCKS.iter().filter(|(block, _)| block.includes(network));
    let smallest = blocks.max_by_key(|(block, _)| block.length);
    match (smallest, network.family) {
        (Some((_, purpose)), _) => *purpose,
        (None, Family::V4) => PUBLIC_V4,
        (None, Family::V6) => RESERVED_V6,
    }
}

/// Returns the special blocks that are a part of a network. A block inside another block
/// is not in the list.
pub fn inside(network: Network) -> Vec<Purpose> {
    let is_inside = |block: Network| block != network && network.includes(block);
    let is_top = |block: Network| {
        !BLOCKS
            .iter()
            .any(|(other, _)| *other != block && is_inside(*other) && other.includes(block))
    };
    let blocks = BLOCKS.iter().filter(|(block, _)| is_inside(*block));
    let blocks = blocks.filter(|(block, _)| is_top(*block));
    blocks.map(|(_, purpose)| *purpose).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::parse_with_address;

    fn name(text: &str) -> &'static str {
        of(Network::parse(text).unwrap()).name
    }

    #[test]
    fn every_block_is_a_network() {
        assert_eq!(BLOCKS.len(), V4.len() + V6.len());
        for (network, purpose) in BLOCKS.iter() {
            let (_, address) = parse_with_address(purpose.block).unwrap();
            assert_eq!(network.address(), address, "{}", purpose.block);
            assert!(purpose.detail.ends_with('.'), "{}", purpose.detail);
            assert!(purpose.source.starts_with("RFC "), "{}", purpose.source);
        }
    }

    // The registries of the IANA contain the blocks.
    #[test]
    fn an_address_has_the_purpose_of_the_smallest_block() {
        let cases = [
            ("0.0.0.0", "Unspecified"),
            ("10.1.2.3", "Private"),
            ("172.31.255.255", "Private"),
            ("172.32.0.0", "Public"),
            ("100.127.0.1", "Shared"),
            ("192.0.0.9", "Port control anycast"),
            ("192.0.2.0/24", "Documentation"),
            ("192.0.0.0/16", "Public"),
            ("224.0.0.251", "Link multicast"),
            ("255.255.255.255", "Broadcast"),
            ("240.0.0.1", "Reserved"),
            ("::", "Unspecified"),
            ("::1", "Loopback"),
            ("::ffff:192.0.2.1", "IPv4-mapped"),
            ("2001:db8::1", "Documentation"),
            ("2001:0:4136::1", "Teredo"),
            ("2a00::1", "Public"),
            ("fd00::1", "Private"),
            ("fe80::1", "Link-local"),
            ("ff02::fb", "Link multicast"),
            ("4000::", "Reserved"),
        ];
        for (address, expected) in cases {
            assert_eq!(name(address), expected, "{address}");
        }
    }

    #[test]
    fn a_large_network_contains_special_blocks() {
        let names = |text: &str| -> Vec<_> {
            let blocks = inside(Network::parse(text).unwrap());
            blocks.iter().map(|purpose| purpose.block).collect()
        };
        assert_eq!(names("192.0.0.0/16"), ["192.0.0.0/24", "192.0.2.0/24"]);
        assert_eq!(names("10.0.0.0/8"), Vec::<&str>::new());
        assert_eq!(names("192.0.2.0/24"), Vec::<&str>::new());
        assert_eq!(
            names("fc00::/6"),
            ["fc00::/7", "fe80::/10", "fec0::/10", "ff00::/8"]
        );
    }
}
