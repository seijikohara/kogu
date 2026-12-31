//! Divides a network into smaller networks.

use kogu_tool::{Cell, Column, Control, Problem, Report, Table, Tone, format};

use super::read;
use crate::{address::Family, list::CHECK_INTERVAL};

/// The most networks in the table. An IPv4 network with the prefix /16 has the same
/// number of addresses.
const SHOWN_NETWORKS: usize = 65_536;

/// Divides the network in a text into networks with the prefix `length`.
pub fn report(text: &str, length: i64, control: &Control) -> Result<Report, Problem> {
    let (network, _) = super::source(text)?;
    let highest = network.family.bits();
    let length = u8::try_from(length).unwrap_or(u8::MAX);
    if length < network.length || length > highest {
        let label = network.family.label();
        let message = if length > highest {
            format!("The prefix /{length} is too large for {label}.")
        } else {
            let own = network.length;
            format!("The prefix /{length} is shorter than the prefix /{own} of the network.")
        };
        let hint = format!("Select a number from {} to {highest}.", network.length);
        return Err(Problem::new(message).hint(hint).in_field("prefix"));
    }
    let has_broadcast = network.family == Family::V4;
    let mut columns = vec![
        Column::code("Network"),
        Column::code("First host"),
        Column::code("Last host"),
    ];
    if has_broadcast {
        columns.push(Column::code("Broadcast"));
    }
    let mut rows = Vec::new();
    for (index, part) in network.split(length).take(SHOWN_NETWORKS).enumerate() {
        if index % CHECK_INTERVAL == 0 {
            control.check()?;
        }
        // The number of an IPv6 address is too long for the order. All columns have the
        // order of the networks.
        let cell = |text: String| Cell::ordered(text, index as f64);
        let (first, last) = part.hosts();
        let mut row = vec![
            cell(part.to_string()),
            cell(first.to_string()),
            cell(last.to_string()),
        ];
        if has_broadcast {
            let broadcast = match part.host_bits() {
                0 | 1 => String::new(),
                _ => part.family.address(part.last()).to_string(),
            };
            row.push(cell(broadcast));
        }
        rows.push(row);
    }
    let count = read::size(length - network.length);
    let networks = if length == network.length {
        "network"
    } else {
        "networks"
    };
    let size = read::size(highest - length);
    let each = if length == highest {
        "1 address".to_owned()
    } else {
        format!("{size} addresses")
    };
    let mut report = super::report_of_one(text).note(
        Tone::Plain,
        format!("{network} contains {count} {networks} with {each} each."),
    );
    let limit = SHOWN_NETWORKS as u128;
    let has_more = 1u128
        .checked_shl(u32::from(length - network.length))
        .is_none_or(|count| count > limit);
    if has_more {
        let shown = format::number(SHOWN_NETWORKS as u64);
        let text = format!("The table shows only the first {shown} networks.");
        report = report.note(Tone::Caution, text);
    }
    Ok(report.with(Table {
        title: "Networks".to_owned(),
        columns,
        rows,
    }))
}
