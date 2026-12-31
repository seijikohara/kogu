//! The numbers and the forms of MAC addresses.

use std::net::Ipv6Addr;

use kogu_tool::{Problem, format};

use crate::address::shorten;

const LENGTH: usize = 6;
/// The bit of the first byte that marks a group of devices.
const GROUP_BIT: u8 = 0x01;
/// The bit of the first byte that marks an address from software.
const PRIVATE_BIT: u8 = 0x02;
const HINT: &str = "Type an address such as 00:00:5e:00:53:01.";

/// The hardware address of a network interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mac(pub [u8; LENGTH]);

impl Mac {
    /// Reads an address with colons, hyphens, dots, or without separators.
    ///
    /// # Errors
    ///
    /// Returns a problem that explains the wrong part. Its place belongs to `text`.
    pub fn parse(text: &str) -> Result<Self, Problem> {
        let whole = 0..text.len();
        let is_separator = |c: char| matches!(c, ':' | '-' | '.');
        if let Some((index, wrong)) = text
            .char_indices()
            .find(|(_, c)| !c.is_ascii_hexdigit() && !is_separator(*c))
        {
            let message = format!("The character {wrong:?} cannot be in a MAC address.");
            return Err(Problem::new(message)
                .hint(HINT)
                .at(index..index + wrong.len_utf8()));
        }
        let shown = shorten(text);
        let Some(separator) = text.chars().find(|c| is_separator(*c)) else {
            if text.len() != 2 * LENGTH {
                let digits = format::count(text.len(), "digit");
                let message = format!("The address {shown} has {digits} instead of 12.");
                return Err(Problem::new(message).hint(HINT).at(whole));
            }
            return Self::from_digits(text).ok_or_else(|| wrong(&shown, text));
        };
        if text.contains(|c| is_separator(c) && c != separator) {
            return Err(
                Problem::new(format!("The address {shown} mixes different separators."))
                    .hint("Use only colons, only hyphens, or only dots.")
                    .at(whole),
            );
        }
        if separator == '.' {
            let is_usual = text.split('.').all(|group| group.len() == 4);
            let digits = text.replace('.', "");
            let address = Self::from_digits(&digits).filter(|_| is_usual);
            return address.ok_or_else(|| wrong(&shown, text));
        }
        let count = text.split(separator).count();
        if count != LENGTH {
            let groups = format::count(count, "group");
            let message = format!("The address {shown} has {groups} instead of 6.");
            return Err(Problem::new(message).hint(HINT).at(whole));
        }
        let mut octets = [0; LENGTH];
        let mut start = 0;
        for (octet, group) in octets.iter_mut().zip(text.split(separator)) {
            if group.is_empty() {
                let message = format!("A group is empty in the address {shown}.");
                return Err(Problem::new(message).hint(HINT).at(whole));
            }
            *octet = u8::from_str_radix(group, 16)
                .ok()
                .filter(|_| group.len() <= 2)
                .ok_or_else(|| {
                    let digits = format::count(group.len(), "digit");
                    Problem::new(format!("The group {} has {digits}.", shorten(group)))
                        .hint("Each group of a MAC address has 2 digits.")
                        .at(start..start + group.len())
                })?;
            start += group.len() + 1;
        }
        Ok(Self(octets))
    }

    fn from_digits(digits: &str) -> Option<Self> {
        if digits.len() != 2 * LENGTH {
            return None;
        }
        let number = u64::from_str_radix(digits, 16).ok()?;
        let [_, _, octets @ ..] = number.to_be_bytes();
        Some(Self(octets))
    }

    /// Returns whether software selected the address.
    pub fn is_private(self) -> bool {
        self.0[0] & PRIVATE_BIT != 0
    }

    /// Returns whether the address belongs to a group of devices.
    pub fn is_group(self) -> bool {
        self.0[0] & GROUP_BIT != 0
    }

    /// Returns the bytes in lowercase with a separator.
    pub fn joined(self, separator: &str) -> String {
        join(&self.0, separator)
    }

    /// Returns the form of Cisco, such as `0000.5e00.5301`.
    pub fn dotted(self) -> String {
        let [a, b, c, d, e, f] = self.0;
        format!("{a:02x}{b:02x}.{c:02x}{d:02x}.{e:02x}{f:02x}")
    }

    /// Returns the modified EUI-64 for an IPv6 address (RFC 4291, appendix A). The
    /// private bit has its inverse value.
    pub fn interface_identifier(self) -> [u8; 8] {
        let [a, b, c, d, e, f] = self.0;
        [a ^ PRIVATE_BIT, b, c, 0xff, 0xfe, d, e, f]
    }

    /// Returns the IPv6 address that the interface can have inside its link.
    pub fn link_local(self) -> Ipv6Addr {
        const PREFIX: u128 = 0xfe80 << 112;
        let identifier = u64::from_be_bytes(self.interface_identifier());
        Ipv6Addr::from_bits(PREFIX | u128::from(identifier))
    }
}

/// Returns bytes as lowercase digits with a separator.
pub fn join(bytes: &[u8], separator: &str) -> String {
    let bytes: Vec<_> = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    bytes.join(separator)
}

fn wrong(shown: &str, text: &str) -> Problem {
    Problem::new(format!("\"{shown}\" is not a MAC address."))
        .hint(HINT)
        .at(0..text.len())
}
