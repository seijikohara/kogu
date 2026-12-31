//! The tool that calculates, splits, and merges IP networks.

mod contains;
mod merge;
mod read;
mod split;

use kogu_tool::{
    Choice, Clip, Confidence, Control, Field, Group, Info, Input, Language, Problem, Recognition,
    Report, Tone, Tool, format,
};

use crate::{
    list,
    network::{Network, Span, has_empty_mask},
    purpose,
};

static INFO: Info = Info {
    id: "subnet",
    name: "Subnet",
    summary: "Calculate, split, and merge IP networks",
    group: Group::Network,
    keywords: &[
        "cidr", "netmask", "ipv4", "ipv6", "prefix", "vlsm", "wildcard",
    ],
    icon: "network",
    contacts: None,
};

const READ: &str = "read";
const SPLIT: &str = "split";
const MERGE: &str = "merge";
const CONTAINS: &str = "contains";
const MODES: &[Choice] = &[
    Choice::new(READ, "Read"),
    Choice::new(SPLIT, "Split"),
    Choice::new(MERGE, "Merge"),
    Choice::new(CONTAINS, "Contains"),
];

/// The prefix of a usual small network with 64 IPv4 addresses.
const DEFAULT_PREFIX: i64 = 26;
/// The most rows of a table.
const ROW_LIMIT: usize = 100_000;
/// The longest list that the start page reads, in bytes.
const RECOGNIZED_LENGTH: usize = 64 * 1024;

/// Calculates, splits, and merges IP networks.
#[derive(Debug)]
pub struct Subnet;

impl Tool for Subnet {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn modes(&self) -> &'static [Choice] {
        MODES
    }

    fn fields(&self, input: &Input) -> Vec<Field> {
        const ONE: Field = Field::line("source", "Network").hint("192.0.2.0/24");
        const SEVERAL: Field = Field::text("source", "Networks", Language::Plain)
            .hint("One network or range per line");
        match input.mode() {
            SPLIT => vec![
                ONE,
                Field::number("prefix", "New prefix", DEFAULT_PREFIX, 1, 128),
            ],
            MERGE => vec![SEVERAL],
            CONTAINS => vec![
                SEVERAL,
                Field::text("addresses", "Addresses", Language::Plain).hint("One address per line"),
            ],
            _ => vec![ONE.help("Type a prefix, a mask, or a wildcard after the address.")],
        }
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        let source = input.text("source");
        match input.mode() {
            SPLIT => split::report(source, input.number("prefix"), control),
            MERGE => merge::report(source, control),
            CONTAINS => contains::report(source, input.text("addresses"), control),
            _ => read::report(source),
        }
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Text(text) = clip else {
            return None;
        };
        if text.len() > RECOGNIZED_LENGTH || !text.contains(['/', ' ']) {
            return None;
        }
        if text.contains('\n') {
            return recognize_list(text);
        }
        let network = Network::parse(text).ok()?;
        let confidence = if text.contains('/') {
            Confidence::Certain
        } else {
            Confidence::Likely
        };
        let purpose = purpose::of(network).name.to_lowercase();
        let count = read::size(network.host_bits());
        let noun = if network.host_bits() == 0 {
            "address"
        } else {
            "addresses"
        };
        let family = network.family.label();
        let description = format!("{family} network, {count} {noun}, {purpose}");
        let input = Input::new(READ).with("source", text);
        Some(Recognition::new(confidence, description, input))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        let input = Input::new(mode);
        Some(match mode {
            SPLIT => input.with("source", "192.0.2.0/24"),
            MERGE => input.with(
                "source",
                "192.0.2.0/25\n192.0.2.128/26\n192.0.2.192 - 192.0.2.255\n192.0.2.16/28\n2001:db8::/33\n2001:db8:8000::/33\n",
            ),
            CONTAINS => input
                .with("source", "192.0.2.0/24\n192.0.2.128/25\n2001:db8::/32\n")
                .with("addresses", "192.0.2.10\n192.0.2.200\n198.51.100.7\n2001:db8::1\n"),
            _ => input.with("source", "192.0.2.10/26"),
        })
    }
}

/// Recognizes several lines with a network in each line.
fn recognize_list(text: &str) -> Option<Recognition> {
    let mut count = 0;
    for item in list::items(text) {
        if !item.text.contains('/') || Network::parse(item.text).is_err() {
            return None;
        }
        count += 1;
    }
    let description = format!("List of {}", format::count(count, "IP network"));
    let input = Input::new(MERGE).with("source", text);
    (count > 0).then(|| Recognition::new(Confidence::Certain, description, input))
}

/// A line of a list.
struct Entry<'a> {
    line: usize,
    text: &'a str,
    span: Span,
}

/// Reads the networks and the ranges in the field `source`.
fn entries<'a>(text: &'a str, control: &Control) -> Result<Vec<Entry<'a>>, Problem> {
    let mut entries = Vec::new();
    for item in list::items(text) {
        if entries.len() % list::CHECK_INTERVAL == 0 {
            control.check()?;
        }
        let span = Span::parse(item.text).map_err(|problem| item.problem(problem, "source"))?;
        entries.push(Entry {
            line: item.line,
            text: item.text,
            span,
        });
    }
    if entries.is_empty() {
        return Err(list::empty("network", "source"));
    }
    Ok(entries)
}

/// The sentence about a mask that can be a wildcard.
const EMPTY_MASK: &str = "The mask 0.0.0.0 selects all addresses. In an access list of a router, \
                          the same text is a wildcard that selects only one address.";

/// Creates the report for one network. A mask with two meanings has a note.
fn report_of_one(text: &str) -> Report {
    if has_empty_mask(text.trim()) {
        Report::new().note(Tone::Caution, EMPTY_MASK)
    } else {
        Report::new()
    }
}

/// Creates the report for a list. The first mask with two meanings has a note.
fn report_of_list(entries: &[Entry<'_>]) -> Report {
    let entry = entries.iter().find(|entry| has_empty_mask(entry.text));
    entry.map_or_else(Report::new, |entry| {
        let text = format!("Line {}: {EMPTY_MASK}", format::number(entry.line as u64));
        Report::new().note(Tone::Caution, text)
    })
}

/// Reads the network in the field `source`, and returns it with the typed address.
fn source(text: &str) -> Result<(Network, std::net::IpAddr), Problem> {
    let value = text.trim();
    let start = text.len() - text.trim_start().len();
    crate::network::parse_with_address(value).map_err(|problem| {
        let problem = if value.contains(['-', '–']) && Span::parse(value).is_ok() {
            Problem::new("The text is a range, and not one network.")
                .hint("Select the mode Merge to change the range to networks.")
                .at(0..value.len())
        } else {
            problem
        };
        crate::network::move_place(problem, start).in_field("source")
    })
}

#[cfg(test)]
mod tests;
