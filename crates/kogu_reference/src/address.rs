//! Numbers, texts, and names of IP addresses.

use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    ops::Range,
};

use kogu_tool::Problem;

/// The version of an IP address.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Family {
    V4,
    V6,
}

impl Family {
    /// Returns the version of an address.
    pub fn of(address: IpAddr) -> Self {
        match address {
            IpAddr::V4(_) => Self::V4,
            IpAddr::V6(_) => Self::V6,
        }
    }

    /// Returns the name for the user.
    pub fn label(self) -> &'static str {
        match self {
            Self::V4 => "IPv4",
            Self::V6 => "IPv6",
        }
    }

    /// Returns the number of bits in an address.
    pub fn bits(self) -> u8 {
        match self {
            Self::V4 => 32,
            Self::V6 => 128,
        }
    }

    /// Returns the highest number of an address.
    pub fn highest(self) -> u128 {
        match self {
            Self::V4 => u128::from(u32::MAX),
            Self::V6 => u128::MAX,
        }
    }

    /// Returns the address with a number. An IPv4 address uses the low 32 bits.
    pub fn address(self, number: u128) -> IpAddr {
        match self {
            Self::V4 => IpAddr::V4(Ipv4Addr::from_bits(low_32_bits(number))),
            Self::V6 => IpAddr::V6(Ipv6Addr::from_bits(number)),
        }
    }
}

/// Returns the last 32 bits of a number.
pub fn low_32_bits(number: u128) -> u32 {
    u32::try_from(number & u128::from(u32::MAX)).unwrap_or_default()
}

/// Returns the number of an address.
pub fn number(address: IpAddr) -> u128 {
    match address {
        IpAddr::V4(address) => u128::from(address.to_bits()),
        IpAddr::V6(address) => address.to_bits(),
    }
}

/// Returns the name for a reverse lookup in the DNS.
pub fn reverse_name(address: IpAddr) -> String {
    zone_name(address, Family::of(address).bits())
}

/// Returns the reverse name for the first bits of an address. The function uses only
/// complete parts of the name. A part has 8 bits for IPv4, and 4 bits for IPv6.
pub fn zone_name(address: IpAddr, bits: u8) -> String {
    let (mut labels, ending): (Vec<String>, _) = match address {
        IpAddr::V4(address) => {
            let octets = address.octets();
            let octets = octets.iter().take(usize::from(bits / 8));
            (octets.map(u8::to_string).collect(), "in-addr.arpa")
        }
        IpAddr::V6(address) => {
            let digits = format!("{:032x}", address.to_bits());
            let digits = digits.chars().take(usize::from(bits / 4));
            (digits.map(String::from).collect(), "ip6.arpa")
        }
    };
    labels.reverse();
    labels.push(ending.to_owned());
    labels.join(".")
}

/// Reads the complete name of a reverse lookup.
pub fn from_reverse_name(name: &str) -> Option<IpAddr> {
    /// The length of the longest name, with a dot at the end.
    const LONGEST: usize = 73;
    if name.len() > LONGEST {
        return None;
    }
    let name = name.strip_suffix('.').unwrap_or(name).to_ascii_lowercase();
    if let Some(octets) = name.strip_suffix(".in-addr.arpa") {
        let octets: Vec<_> = octets.rsplit('.').collect();
        return octets.join(".").parse().ok().map(IpAddr::V4);
    }
    let digits: Vec<_> = name.strip_suffix(".ip6.arpa")?.rsplit('.').collect();
    let is_digit = |digit: &&str| digit.len() == 1 && digit.as_bytes()[0].is_ascii_hexdigit();
    if digits.len() != 32 || !digits.iter().all(is_digit) {
        return None;
    }
    let number = u128::from_str_radix(&digits.concat(), 16).ok()?;
    Some(IpAddr::V6(Ipv6Addr::from_bits(number)))
}

/// Reads an address in its usual form.
///
/// # Errors
///
/// Returns a problem that explains the wrong part. Its place belongs to `text`.
pub fn parse(text: &str) -> Result<IpAddr, Problem> {
    text.parse().map_err(|_| {
        if text.contains(':') {
            wrong_v6(text)
        } else {
            wrong_v4(text)
        }
    })
}

fn wrong_v4(text: &str) -> Problem {
    let shown = shorten(text);
    let whole = 0..text.len();
    let is_numeric = text
        .bytes()
        .all(|byte| byte.is_ascii_digit() || byte == b'.');
    if !is_numeric || !text.contains('.') {
        return Problem::new(format!("\"{shown}\" is not an IP address."))
            .hint("Type an address such as 192.0.2.10 or 2001:db8::1.")
            .at(whole);
    }
    let mut start = 0;
    let mut count = 0;
    for part in text.split('.') {
        let place = start..start + part.len();
        start = place.end + 1;
        count += 1;
        if part.is_empty() {
            return Problem::new(format!("A number is missing in {shown}."))
                .hint("An IPv4 address has 4 numbers with a dot between them.")
                .at(whole);
        }
        if part.len() > 1 && part.starts_with('0') {
            let part = shorten(part);
            return Problem::new(format!("The number {part} in {shown} starts with a zero."))
                .hint("Remove the zero. Some programs read such a number as octal.")
                .at(place);
        }
        if part.parse::<u8>().is_err() {
            let part = shorten(part);
            return Problem::new(format!("The number {part} in {shown} is larger than 255."))
                .hint("Each number of an IPv4 address is from 0 to 255.")
                .at(place);
        }
    }
    Problem::new(format!(
        "The address {shown} has {count} numbers instead of 4."
    ))
    .hint("An IPv4 address has 4 numbers with a dot between them.")
    .at(whole)
}

fn wrong_v6(text: &str) -> Problem {
    const RULE: &str = "An IPv6 address has 8 groups, and one :: can replace groups of zeros.";
    let shown = shorten(text);
    let whole = 0..text.len();
    if let Some((index, wrong)) = text
        .char_indices()
        .find(|(_, c)| !c.is_ascii_hexdigit() && !matches!(c, ':' | '.'))
    {
        let wrong_place: Range<usize> = index..index + wrong.len_utf8();
        return Problem::new(format!(
            "The character {wrong:?} cannot be in an IPv6 address."
        ))
        .hint("Use the digits 0 to 9, the letters a to f, and colons.")
        .at(wrong_place);
    }
    if text.matches("::").count() > 1 {
        return Problem::new(format!("The address {shown} contains :: more than once."))
            .hint("Write the zeros of one of the two places.")
            .at(whole);
    }
    let mut start = 0;
    for part in text.split(':') {
        if part.len() > 4 && !part.contains('.') {
            let group = shorten(part);
            return Problem::new(format!("The group {group} has more than 4 digits."))
                .hint(RULE)
                .at(start..start + part.len());
        }
        start += part.len() + 1;
    }
    Problem::new(format!(
        "The address {shown} is not a complete IPv6 address."
    ))
    .hint(RULE)
    .at(whole)
}

/// Returns a text for a sentence. A long text loses its end.
pub fn shorten(text: &str) -> String {
    /// The longest usual address has 45 characters.
    const LONGEST: usize = 48;
    match text.char_indices().nth(LONGEST) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    // The names are from the module `ipaddress` of Python 3.15.
    #[test]
    fn an_address_has_a_reverse_name() {
        let names = [
            ("192.0.2.10", "10.2.0.192.in-addr.arpa"),
            (
                "2001:db8::1",
                "1.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.8.b.d.0.1.0.0.2.ip6.arpa",
            ),
        ];
        for (text, name) in names {
            assert_eq!(reverse_name(address(text)), name);
            assert_eq!(from_reverse_name(name), Some(address(text)));
            let name = format!("{}.", name.to_uppercase());
            assert_eq!(from_reverse_name(&name), Some(address(text)));
        }
    }

    #[test]
    fn a_zone_has_the_complete_parts_of_the_name() {
        assert_eq!(zone_name(address("192.0.2.10"), 24), "2.0.192.in-addr.arpa");
        assert_eq!(zone_name(address("192.0.2.10"), 0), "in-addr.arpa");
        let name = "8.b.d.0.1.0.0.2.ip6.arpa";
        assert_eq!(zone_name(address("2001:db8::"), 32), name);
    }

    #[test]
    fn an_incomplete_reverse_name_is_no_address() {
        for name in [
            "in-addr.arpa",
            "2.0.192.in-addr.arpa",
            "300.2.0.192.in-addr.arpa",
            "1.0.ip6.arpa",
            "値.ip6.arpa",
            "",
        ] {
            assert_eq!(from_reverse_name(name), None, "{name}");
        }
    }

    #[test]
    fn a_problem_names_the_wrong_part() {
        let cases = [
            ("192.0.2.256", "is larger than 255", 8..11),
            ("192.0.02.1", "starts with a zero", 6..8),
            ("192.0.2", "has 3 numbers instead of 4", 0..7),
            ("192.0..1", "A number is missing", 0..8),
            ("example", "is not an IP address", 0..7),
            ("値", "is not an IP address", 0..3),
            ("2001:db8::g", "The character 'g'", 10..11),
            ("2001::db8::1", "more than once", 0..12),
            ("2001:db800::1", "more than 4 digits", 5..10),
            ("2001:db8:1", "is not a complete", 0..10),
        ];
        for (text, message, place) in cases {
            let problem = parse(text).unwrap_err();
            assert!(problem.message.contains(message), "{}", problem.message);
            assert!(problem.message.ends_with('.'), "{}", problem.message);
            assert_eq!(problem.place, Some(place), "{text}");
        }
        let problem = parse(&"1".repeat(1_000_000)).unwrap_err();
        assert!(problem.message.len() < 200);
    }

    #[test]
    fn a_number_has_an_address() {
        // The numbers are from the module `ipaddress` of Python 3.15.
        let numbers = [
            ("192.0.2.10", 3_221_225_994),
            (
                "2001:db8::1",
                42_540_766_411_282_592_856_903_984_951_653_826_561,
            ),
        ];
        for (text, expected) in numbers {
            let address = address(text);
            assert_eq!(number(address), expected);
            assert_eq!(Family::of(address).address(expected), address);
        }
        assert_eq!(
            Family::V4.address(Family::V4.highest()),
            address("255.255.255.255")
        );
        assert_eq!(low_32_bits(u128::MAX), u32::MAX);
    }
}
