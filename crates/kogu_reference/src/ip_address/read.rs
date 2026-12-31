//! The forms of an IP address in a text.

use std::net::IpAddr;

use kogu_tool::Problem;

use crate::address::{self, Family, shorten};

/// An address from a text.
#[derive(Debug)]
pub struct Reading {
    /// The address.
    pub address: IpAddr,
    /// The network interface after a `%`.
    pub zone: Option<String>,
    /// Why other programs can read another address, as a complete sentence.
    pub warning: Option<String>,
    /// The address if each number is decimal. The value is empty if it is equal to the
    /// address.
    pub with_decimal_numbers: Option<IpAddr>,
}

impl From<IpAddr> for Reading {
    fn from(address: IpAddr) -> Self {
        Self {
            address,
            zone: None,
            warning: None,
            with_decimal_numbers: None,
        }
    }
}

/// Reads an address in its usual form, with an optional zone and with optional brackets.
pub fn usual(text: &str) -> Option<(IpAddr, Option<&str>)> {
    let inner = text
        .strip_prefix('[')
        .and_then(|text| text.strip_suffix(']'));
    let (address, zone) = match inner.unwrap_or(text).split_once('%') {
        Some((_, "")) => return None,
        Some((address, zone)) => (address, Some(zone)),
        None => (inner.unwrap_or(text), None),
    };
    let address: IpAddr = address.parse().ok()?;
    let is_v6 = Family::of(address) == Family::V6;
    let is_usual = is_v6 || (zone.is_none() && inner.is_none());
    is_usual.then_some((address, zone))
}

/// Reads an address, a number, or a reverse name.
///
/// # Errors
///
/// Returns a problem that explains the wrong part. Its place belongs to `text`.
pub fn read(text: &str) -> Result<Reading, Problem> {
    if let Some((address, zone)) = usual(text) {
        return Ok(Reading {
            zone: zone.map(str::to_owned),
            ..address.into()
        });
    }
    if let Some(address) = address::from_reverse_name(text) {
        return Ok(address.into());
    }
    if text.contains('/') {
        return Err(
            Problem::new("The text contains a slash, so it is not one address.")
                .hint("Use the tool Subnet for a network.")
                .at(0..text.len()),
        );
    }
    if text.contains(':') {
        if let Some((_, "" | "]")) = text.split_once('%') {
            return Err(Problem::new("The name of the zone after the % is missing.")
                .hint("Type the name of a network interface, such as en0.")
                .at(0..text.len()));
        }
        return address::parse(text).map(Reading::from);
    }
    if let Some(address) = binary(text) {
        return Ok(address.into());
    }
    if text.contains('.') {
        return match loose(text) {
            Some(reading) => Ok(reading),
            None => address::parse(text).map(Reading::from),
        };
    }
    number(text)
}

/// Reads the bits of an address.
fn binary(text: &str) -> Option<IpAddr> {
    /// The bits of an IPv6 address with a separator after each bit.
    const LONGEST: usize = 256;
    if text.len() > LONGEST {
        return None;
    }
    let digits: String = text
        .strip_prefix("0b")
        .unwrap_or(text)
        .chars()
        .filter(|c| !matches!(c, ' ' | '.' | '_'))
        .collect();
    let family = match digits.len() {
        32 => Family::V4,
        128 => Family::V6,
        _ => return None,
    };
    // The function accepts a plus sign.
    let is_binary = digits.bytes().all(|digit| matches!(digit, b'0' | b'1'));
    let number = u128::from_str_radix(&digits, 2).ok()?;
    is_binary.then(|| family.address(number))
}

/// The base of a number.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Base {
    Decimal,
    Octal,
    Hexadecimal,
}

/// Reads a number as the function `inet_aton` of C does. A zero at the start means octal,
/// and `0x` means hexadecimal.
fn part(text: &str) -> Option<(u128, Base)> {
    let hexadecimal = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X"));
    let (digits, radix, base) = if let Some(digits) = hexadecimal {
        (digits, 16, Base::Hexadecimal)
    } else if text.len() > 1 && text.starts_with('0') {
        (&text[1..], 8, Base::Octal)
    } else {
        (text, 10, Base::Decimal)
    };
    let is_number = digits.bytes().all(|digit| digit.is_ascii_hexdigit());
    let number = u128::from_str_radix(digits, radix).ok()?;
    is_number.then_some((number, base))
}

/// Joins the numbers of an IPv4 address. The last number fills all bytes that are left.
fn join(numbers: &[u128]) -> Option<IpAddr> {
    let (last, first) = numbers.split_last()?;
    let bytes_left = 4usize.checked_sub(first.len()).filter(|left| *left > 0)?;
    let bits_left = bytes_left * 8;
    if first.iter().any(|number| *number > 0xff) || *last >> bits_left != 0 {
        return None;
    }
    let first = first.iter().fold(0, |sum, number| sum << 8 | number);
    Some(Family::V4.address(first << bits_left | last))
}

/// Reads an IPv4 address with less than 4 numbers, or with numbers that are not decimal.
fn loose(text: &str) -> Option<Reading> {
    let texts: Vec<_> = text.split('.').collect();
    let decimal: Option<Vec<u128>> = texts
        .iter()
        .map(|text| {
            let is_decimal = text.bytes().all(|digit| digit.is_ascii_digit());
            text.parse().ok().filter(|_| is_decimal)
        })
        .collect();
    let decimal = decimal.and_then(|numbers| join(&numbers));
    let parts: Option<Vec<_>> = texts.iter().map(|text| part(text)).collect();
    let shown = shorten(text);
    let Some(parts) = parts else {
        // A number such as 08 is not octal.
        let address = decimal?;
        let warning = format!(
            "A number in {shown} starts with a zero but is not octal. Some programs reject the address."
        );
        return Some(Reading {
            warning: Some(warning),
            ..address.into()
        });
    };
    let numbers: Vec<_> = parts.iter().map(|(number, _)| *number).collect();
    let address = join(&numbers)?;
    let is_octal = parts.iter().any(|(_, base)| *base == Base::Octal);
    let other = decimal.filter(|decimal| is_octal && *decimal != address);
    let warning = match other {
        Some(other) => format!(
            "Some programs read {shown} with octal numbers as {address}. Others read it as {other}, or reject it."
        ),
        None if parts.len() < 4 => format!(
            "The address {shown} has less than 4 numbers. Programs such as ping read it as {address}, and others reject it."
        ),
        None => format!(
            "Programs such as ping read {shown} as {address}. Others reject numbers that are not decimal."
        ),
    };
    Some(Reading {
        warning: Some(warning),
        with_decimal_numbers: other,
        ..address.into()
    })
}

/// Reads an address that is one number.
fn number(text: &str) -> Result<Reading, Problem> {
    let whole = 0..text.len();
    let is_hexadecimal = text.bytes().all(|digit| digit.is_ascii_hexdigit());
    let has_letter = text.bytes().any(|digit| digit.is_ascii_alphabetic());
    if is_hexadecimal && matches!(text.len(), 8 | 32) && (has_letter || text.len() == 32) {
        return Ok(hexadecimal(text)
            .ok_or_else(|| address_problem(text))?
            .into());
    }
    let is_decimal = !text.is_empty() && text.bytes().all(|digit| digit.is_ascii_digit());
    let digits = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X"));
    let is_prefixed = digits.is_some_and(|digits| {
        !digits.is_empty() && digits.bytes().all(|digit| digit.is_ascii_hexdigit())
    });
    if !is_decimal && !is_prefixed {
        return Err(address_problem(text));
    }
    let too_large = || {
        Problem::new(format!(
            "The number {} is too large for an IP address.",
            shorten(text)
        ))
        .hint("The highest IPv6 address is a number with 128 bits.")
        .at(whole)
    };
    if let Some(digits) = digits {
        return Ok(hexadecimal(digits).ok_or_else(too_large)?.into());
    }
    let address = |number: u128| {
        let is_v4 = number <= Family::V4.highest();
        let family = if is_v4 { Family::V4 } else { Family::V6 };
        family.address(number)
    };
    let decimal = address(text.parse().map_err(|_| too_large())?);
    // An octal number is only usual for IPv4.
    let octal =
        part(text).filter(|(number, base)| *base == Base::Octal && *number <= Family::V4.highest());
    let Some((octal, _)) = octal else {
        return Ok(decimal.into());
    };
    let octal = address(octal);
    let warning = format!(
        "Some programs read {text} as an octal number, which is {octal}. As a decimal number, it is {decimal}."
    );
    let is_v4 = Family::of(decimal) == Family::V4;
    Ok(Reading {
        warning: Some(warning),
        with_decimal_numbers: (is_v4 && decimal != octal).then_some(decimal),
        ..octal.into()
    })
}

/// Reads hexadecimal digits. More than 8 digits are an IPv6 address.
fn hexadecimal(digits: &str) -> Option<IpAddr> {
    let number = u128::from_str_radix(digits, 16).ok()?;
    let family = if digits.len() > 8 {
        Family::V6
    } else {
        Family::V4
    };
    Some(family.address(number))
}

fn address_problem(text: &str) -> Problem {
    Problem::new(format!("\"{}\" is not an IP address.", shorten(text)))
        .hint("Type an address such as 192.0.2.10 or 2001:db8::1.")
        .at(0..text.len())
}
