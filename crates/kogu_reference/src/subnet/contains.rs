//! Finds the networks that contain addresses.

use std::{
    collections::{BTreeSet, HashSet},
    net::IpAddr,
};

use kogu_tool::{Cell, Column, Control, Problem, Report, Table, Tone, format};

use super::{ROW_LIMIT, entries, read};
use crate::{
    address,
    list::{self, CHECK_INTERVAL},
    network::Network,
};

/// The most networks of the first list. A range can need 254 networks.
const NETWORK_LIMIT: usize = 200_000;

/// The networks of a list.
#[derive(Default)]
struct Networks {
    networks: HashSet<Network>,
    /// The prefixes that occur in the list.
    lengths: BTreeSet<u8>,
}

impl Networks {
    fn insert(&mut self, network: Network) {
        self.networks.insert(network);
        self.lengths.insert(network.length);
    }

    /// Returns the networks that contain an address. The longest prefix is first.
    fn containing(&self, address: IpAddr) -> impl Iterator<Item = Network> {
        let bits = address::Family::of(address).bits();
        let lengths = self.lengths.range(..=bits).rev();
        let networks = lengths.map(move |length| Network::new(address, *length));
        networks.filter(|network| self.networks.contains(network))
    }
}

/// Returns a table with the networks that contain each address.
pub fn report(source: &str, addresses: &str, control: &Control) -> Result<Report, Problem> {
    let mut networks = Networks::default();
    let entries = entries(source, control)?;
    for entry in &entries {
        for network in entry.span.networks() {
            if networks.networks.len() == NETWORK_LIMIT {
                let limit = format::number(NETWORK_LIMIT as u64);
                let message = format!("The list needs more than {limit} networks.");
                return Err(Problem::new(message)
                    .hint("Remove some of the ranges.")
                    .in_field("source"));
            }
            networks.insert(network);
        }
    }
    let mut rows = Vec::new();
    let (mut count, mut found) = (0, 0);
    for item in list::items(addresses) {
        if count % CHECK_INTERVAL == 0 {
            control.check()?;
        }
        let address = address::parse(item.text);
        let address = address.map_err(|problem| item.problem(problem, "addresses"))?;
        count += 1;
        let containing: Vec<_> = networks.containing(address).collect();
        found += usize::from(!containing.is_empty());
        if rows.len() == ROW_LIMIT {
            continue;
        }
        let longest = match containing.first() {
            Some(network) => network.to_string().into(),
            None => Cell::from("None").tone(Tone::Caution),
        };
        let all: Vec<_> = containing.iter().map(Network::to_string).collect();
        rows.push(vec![read::cell(address), longest, all.join(", ").into()]);
    }
    if count == 0 {
        return Err(list::empty("address", "addresses"));
    }
    let text = match (found, count) {
        (0, 1) => "No network contains the address.".to_owned(),
        (1, 1) => "A network contains the address.".to_owned(),
        _ => format!(
            "The networks contain {} of {} addresses.",
            format::number(found as u64),
            format::number(count as u64)
        ),
    };
    let tone = match found {
        0 => Tone::Caution,
        _ if found == count => Tone::Good,
        _ => Tone::Plain,
    };
    let mut report = super::report_of_list(&entries).note(tone, text);
    if count > rows.len() {
        let shown = format::number(rows.len() as u64);
        let text = format!("The table shows only the first {shown} addresses.");
        report = report.note(Tone::Caution, text);
    }
    Ok(report.with(Table {
        title: "Addresses".to_owned(),
        columns: vec![
            Column::code("Address"),
            Column::code("Longest match"),
            Column::code("All networks"),
        ],
        rows,
    }))
}
