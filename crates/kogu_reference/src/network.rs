//! Blocks of IP addresses.

use std::{fmt, net::IpAddr, ops::Range};

use kogu_tool::{Control, Problem};

use crate::address::{self, Family, shorten};

/// The number of steps between two checks for a cancellation.
const CHECK_INTERVAL: usize = 1024;

/// Returns the number with `count` ones at its end.
fn low_ones(count: u8) -> u128 {
    1u128
        .checked_shl(u32::from(count))
        .map_or(u128::MAX, |bit| bit - 1)
}

/// The addresses with the same first bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Network {
    /// The version of the addresses.
    pub family: Family,
    /// The number of the first address.
    pub first: u128,
    /// The number of equal bits.
    pub length: u8,
}

impl Network {
    /// Creates the network that contains an address. A length above the bits of an
    /// address means one address.
    pub fn new(address: IpAddr, length: u8) -> Self {
        let family = Family::of(address);
        let length = length.min(family.bits());
        let first = address::number(address) & !low_ones(family.bits() - length);
        Self {
            family,
            first,
            length,
        }
    }

    /// Reads a network. The address can have a prefix, a mask, or a wildcard. Without
    /// one of them, the network has one address.
    ///
    /// # Errors
    ///
    /// Returns a problem that explains the wrong part. Its place belongs to `text`.
    pub fn parse(text: &str) -> Result<Self, Problem> {
        parse_with_address(text).map(|(network, _)| network)
    }

    /// Returns the number of bits that differ between the addresses.
    pub fn host_bits(self) -> u8 {
        self.family.bits() - self.length
    }

    /// Returns the number of the last address.
    pub fn last(self) -> u128 {
        self.first | low_ones(self.host_bits())
    }

    /// Returns the first address.
    pub fn address(self) -> IpAddr {
        self.family.address(self.first)
    }

    /// Returns the mask with ones for the equal bits.
    pub fn mask(self) -> IpAddr {
        let ones = !low_ones(self.host_bits());
        self.family.address(ones & self.family.highest())
    }

    /// Returns the mask with ones for the bits that differ.
    pub fn wildcard(self) -> IpAddr {
        self.family.address(low_ones(self.host_bits()))
    }

    /// Returns whether all addresses of the other network are a part of the network.
    pub fn includes(self, other: Self) -> bool {
        self.family == other.family && self.first <= other.first && other.last() <= self.last()
    }

    /// Returns the first and the last address that a computer can have.
    ///
    /// An IPv4 network reserves its first and its last address, except for a link with
    /// two routers (RFC 3021). An IPv6 network reserves its first address (RFC 4291),
    /// with the same exception (RFC 6164).
    pub fn hosts(self) -> (IpAddr, IpAddr) {
        let (first, last) = match (self.host_bits(), self.family) {
            (0 | 1, _) => (self.first, self.last()),
            (_, Family::V4) => (self.first + 1, self.last() - 1),
            (_, Family::V6) => (self.first + 1, self.last()),
        };
        (self.family.address(first), self.family.address(last))
    }

    /// Returns the smaller networks with a longer prefix. A shorter prefix has none.
    pub fn split(self, length: u8) -> impl Iterator<Item = Self> {
        let is_possible = self.length <= length && length <= self.family.bits();
        let step = low_ones(self.family.bits().saturating_sub(length));
        let mut next = is_possible.then_some(self.first);
        std::iter::from_fn(move || {
            let first = next?;
            let end = first | step;
            next = (end < self.last()).then(|| end + 1);
            Some(Self {
                first,
                length,
                ..self
            })
        })
    }
}

impl fmt::Display for Network {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}/{}", self.address(), self.length)
    }
}

/// Reads a network, and returns it with the address in the text.
///
/// # Errors
///
/// Returns a problem that explains the wrong part. Its place belongs to `text`.
pub fn parse_with_address(text: &str) -> Result<(Network, IpAddr), Problem> {
    let separator = text.find(['/', ' ', '\t']);
    let Some(separator) = separator else {
        let address = address::parse(text)?;
        return Ok((Network::new(address, u8::MAX), address));
    };
    let address = address::parse(text[..separator].trim_end())?;
    let rest = &text[separator + 1..];
    let start = text.len() - rest.trim_start_matches([' ', '\t', '/']).len();
    let suffix = &text[start..];
    let place = start..text.len();
    let family = Family::of(address);
    let is_slash = text[separator..start].contains('/');
    let length = if is_slash && suffix.bytes().all(|byte| byte.is_ascii_digit()) {
        prefix(suffix, family)
    } else {
        mask_length(suffix, family)
    };
    let length = length.map_err(|problem| problem.at(place))?;
    Ok((Network::new(address, length), address))
}

/// Returns whether a text has an address with the mask `0.0.0.0`. The mask selects all
/// addresses, and a wildcard with the same text selects one address.
pub fn has_empty_mask(text: &str) -> bool {
    let Some((address, mask)) = text.split_once(['/', ' ', '\t']) else {
        return false;
    };
    let mask = mask.trim_start_matches([' ', '\t', '/']);
    let is_empty = |text: &str| text.parse() == Ok(std::net::Ipv4Addr::UNSPECIFIED);
    // The network `0.0.0.0 0.0.0.0` is the usual form of a default route.
    is_empty(mask) && !is_empty(address)
}

fn prefix(text: &str, family: Family) -> Result<u8, Problem> {
    let label = family.label();
    let highest = family.bits();
    let hint = format!("The prefix of an {label} network is from 0 to {highest}.");
    if text.is_empty() {
        return Err(Problem::new("The number after the slash is missing.").hint(hint));
    }
    match text.parse::<u8>() {
        Ok(length) if length <= highest => Ok(length),
        _ => {
            let message = format!("The prefix /{} is too large for {label}.", shorten(text));
            Err(Problem::new(message).hint(hint))
        }
    }
}

/// Returns the prefix for a mask such as `255.255.255.0`, or for a wildcard such as
/// `0.0.0.255`.
fn mask_length(text: &str, family: Family) -> Result<u8, Problem> {
    let shown = shorten(text);
    let wrong = || {
        Problem::new(format!(
            "\"{shown}\" is not a mask of an {} network.",
            family.label()
        ))
        .hint("Use a prefix such as /24, or a mask such as 255.255.255.0.")
    };
    let mask: IpAddr = text.parse().map_err(|_| wrong())?;
    if Family::of(mask) != family {
        return Err(wrong());
    }
    // The shift moves the first bit of an IPv4 mask to the first bit of the number.
    let bits = address::number(mask) << (128 - u32::from(family.bits()));
    let ones = bits.leading_ones();
    let zeros = bits.leading_zeros().min(u32::from(family.bits()));
    let is_mask = bits.count_ones() == ones;
    let is_wildcard = bits.count_ones() + zeros == u32::from(family.bits());
    let length = if is_mask {
        ones
    } else if is_wildcard {
        zeros
    } else {
        return Err(
            Problem::new(format!("The ones in the mask {shown} are not together."))
                .hint("Use a mask with all ones at the start, such as 255.255.255.0."),
        );
    };
    Ok(u8::try_from(length).unwrap_or(u8::MAX))
}

/// All addresses between two addresses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Span {
    /// The version of the addresses.
    pub family: Family,
    /// The number of the first address.
    pub first: u128,
    /// The number of the last address.
    pub last: u128,
}

impl From<Network> for Span {
    fn from(network: Network) -> Self {
        Self {
            family: network.family,
            first: network.first,
            last: network.last(),
        }
    }
}

impl Span {
    /// Reads a network, or a range such as `192.0.2.5 - 192.0.2.20`. The end of an IPv4
    /// range can be the last number only, such as `192.0.2.5-20`.
    ///
    /// # Errors
    ///
    /// Returns a problem that explains the wrong part. Its place belongs to `text`.
    pub fn parse(text: &str) -> Result<Self, Problem> {
        let Some((start, end)) = text.split_once(['-', '–']) else {
            return Network::parse(text).map(Self::from);
        };
        let first = address::parse(start.trim_end())?;
        let end = end.trim_start();
        let place = text.len() - end.len()..text.len();
        let last = match (first, end.parse::<u8>()) {
            (IpAddr::V4(first), Ok(number)) => {
                let [a, b, c, _] = first.octets();
                IpAddr::from([a, b, c, number])
            }
            _ => address::parse(end).map_err(|problem| move_place(problem, place.start))?,
        };
        let family = Family::of(first);
        if Family::of(last) != family {
            return Err(Problem::new("The range mixes IPv4 and IPv6.")
                .hint("Use two addresses of the same version.")
                .at(place));
        }
        let (first, last) = (address::number(first), address::number(last));
        if last < first {
            return Err(Problem::new("The end of the range is before its start.")
                .hint("Exchange the two addresses.")
                .at(place));
        }
        Ok(Self {
            family,
            first,
            last,
        })
    }

    /// Returns the fewest networks that contain exactly the addresses of the range.
    pub fn networks(self) -> impl Iterator<Item = Network> {
        let mut next = Some(self.first);
        std::iter::from_fn(move || {
            let first = next?;
            let alignment = first.trailing_zeros().min(u32::from(self.family.bits()));
            let mut host_bits = u8::try_from(alignment).unwrap_or(u8::MAX);
            while first | low_ones(host_bits) > self.last {
                host_bits -= 1;
            }
            let end = first | low_ones(host_bits);
            next = (end < self.last).then(|| end + 1);
            Some(Network {
                family: self.family,
                first,
                length: self.family.bits() - host_bits,
            })
        })
    }
}

/// Joins ranges that overlap or that are neighbors. The result is in the order of the
/// addresses.
///
/// # Errors
///
/// Returns a problem if the user cancels the tool.
pub fn merge(spans: &[Span], control: &Control) -> Result<Vec<Span>, Problem> {
    let mut sorted = spans.to_vec();
    sorted.sort_unstable();
    let mut merged: Vec<Span> = Vec::new();
    for (index, span) in sorted.into_iter().enumerate() {
        if index % CHECK_INTERVAL == 0 {
            control.check()?;
        }
        match merged.last_mut() {
            Some(last)
                if last.family == span.family && span.first <= last.last.saturating_add(1) =>
            {
                last.last = last.last.max(span.last);
            }
            _ => merged.push(span),
        }
    }
    Ok(merged)
}

/// Moves the place of a problem from a part to the complete text.
pub fn move_place(mut problem: Problem, start: usize) -> Problem {
    problem.place = problem
        .place
        .map(|place: Range<usize>| place.start + start..place.end + start);
    problem
}

#[cfg(test)]
#[path = "network_tests.rs"]
mod tests;
