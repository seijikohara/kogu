//! Texts for the names in certificates.

use std::net::{Ipv4Addr, Ipv6Addr};

use x509_parser::{
    asn1_rs::{Any, Tag},
    prelude::{GeneralName, X509Name},
};

use crate::bytes;

/// Returns a name with the short types of RFC 4514, such as `C=JP, CN=www.example.com`.
pub fn distinguished(name: &X509Name<'_>) -> String {
    let parts: Vec<_> = name
        .iter()
        .map(|part| {
            let values: Vec<_> = part
                .iter()
                .map(|value| {
                    let id = value.attr_type().to_id_string();
                    let kind = short_type(&id).unwrap_or(&id);
                    format!("{kind}={}", quoted(text(value.attr_value())))
                })
                .collect();
            values.join(" + ")
        })
        .collect();
    if parts.is_empty() {
        return "(empty)".to_owned();
    }
    parts.join(", ")
}

/// Returns the common name, or the complete name if there is no common name.
pub fn short(name: &X509Name<'_>) -> String {
    let common = name.iter_common_name().next();
    common.map_or_else(|| distinguished(name), |value| text(value.attr_value()))
}

fn short_type(id: &str) -> Option<&'static str> {
    Some(match id {
        "2.5.4.3" => "CN",
        "2.5.4.4" => "SN",
        "2.5.4.5" => "serialNumber",
        "2.5.4.6" => "C",
        "2.5.4.7" => "L",
        "2.5.4.8" => "ST",
        "2.5.4.9" => "street",
        "2.5.4.10" => "O",
        "2.5.4.11" => "OU",
        "2.5.4.12" => "title",
        "2.5.4.15" => "businessCategory",
        "2.5.4.17" => "postalCode",
        "2.5.4.42" => "GN",
        "2.5.4.97" => "organizationIdentifier",
        "0.9.2342.19200300.100.1.1" => "UID",
        "0.9.2342.19200300.100.1.25" => "DC",
        "1.2.840.113549.1.9.1" => "emailAddress",
        "1.3.6.1.4.1.311.60.2.1.1" => "jurisdictionL",
        "1.3.6.1.4.1.311.60.2.1.2" => "jurisdictionST",
        "1.3.6.1.4.1.311.60.2.1.3" => "jurisdictionC",
        _ => return None,
    })
}

/// Returns the text of an ASN.1 value. A value without a text has hexadecimal digits.
fn text(value: &Any<'_>) -> String {
    let data = value.data;
    let units = || {
        let (pairs, _) = data.as_chunks();
        pairs.iter().map(|pair| u16::from_be_bytes(*pair))
    };
    match value.tag() {
        Tag::BmpString if data.len().is_multiple_of(2) => char::decode_utf16(units())
            .map(|character| character.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect(),
        // Most programs write Latin-1 into the type.
        Tag::TeletexString => data.iter().map(|byte| char::from(*byte)).collect(),
        _ => match std::str::from_utf8(data) {
            Ok(text) => text.to_owned(),
            Err(_) => bytes::hex_with_colons(data),
        },
    }
}

/// Adds quotation marks to a text that could look like several values.
fn quoted(text: String) -> String {
    let is_special = |character: char| {
        matches!(character, ',' | '+' | '=' | '"' | '\\' | ';') || character.is_control()
    };
    if text.contains(is_special) {
        format!("\"{}\"", text.escape_debug())
    } else {
        text
    }
}

/// Returns the type and the text of a name in an extension.
pub fn general(name: &GeneralName<'_>) -> (&'static str, String) {
    match name {
        GeneralName::DNSName(name) => ("DNS", (*name).to_owned()),
        GeneralName::IPAddress(address) => ("IP address", ip_address(address)),
        GeneralName::RFC822Name(address) => ("Email", (*address).to_owned()),
        GeneralName::URI(address) => ("URI", (*address).to_owned()),
        GeneralName::DirectoryName(name) => ("Name", distinguished(name)),
        GeneralName::RegisteredID(id) => ("Object identifier", id.to_id_string()),
        GeneralName::OtherName(id, value) => {
            let value = bytes::hex_with_colons(value);
            ("Other", format!("{}: {value}", id.to_id_string()))
        }
        GeneralName::X400Address(value) | GeneralName::EDIPartyName(value) => {
            ("Other", bytes::hex_with_colons(value.data))
        }
        GeneralName::Invalid(_, value) => ("Damaged", bytes::hex_with_colons(value)),
    }
}

/// Returns an address, or an address with its mask from a name constraint.
fn ip_address(bytes: &[u8]) -> String {
    if let Ok(address) = <[u8; 4]>::try_from(bytes) {
        return Ipv4Addr::from(address).to_string();
    }
    if let Ok(address) = <[u8; 16]>::try_from(bytes) {
        return Ipv6Addr::from(address).to_string();
    }
    if matches!(bytes.len(), 8 | 32) {
        let (address, mask) = bytes.split_at(bytes.len() / 2);
        return format!("{}/{}", ip_address(address), ip_address(mask));
    }
    bytes::hex_with_colons(bytes)
}
