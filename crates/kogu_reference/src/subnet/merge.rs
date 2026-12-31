//! Joins networks.

use kogu_tool::{Cell, Column, Control, Language, Problem, Report, Table, Text, Tone, format};

use super::{Entry, ROW_LIMIT, entries};
use crate::{
    list::CHECK_INTERVAL,
    network::{self, Span},
};

/// The most networks in the text. A longer text has more than 20 MB.
const NETWORK_LIMIT: usize = 400_000;

/// Returns the fewest networks for the entries of a list.
pub fn report(text: &str, control: &Control) -> Result<Report, Problem> {
    let entries = entries(text, control)?;
    let spans: Vec<_> = entries.iter().map(|entry| entry.span).collect();
    let merged = network::merge(&spans, control)?;
    let mut content = String::new();
    let mut count = 0;
    let mut is_complete = true;
    for network in merged.iter().flat_map(|span| span.networks()) {
        if count % CHECK_INTERVAL == 0 {
            control.check()?;
        }
        if count == NETWORK_LIMIT {
            is_complete = false;
            break;
        }
        content.push_str(&network.to_string());
        content.push('\n');
        count += 1;
    }
    let mut report = super::report_of_list(&entries);
    if is_complete {
        let before = format::count(entries.len(), "entry").replace("entrys", "entries");
        let after = format::count(count, "network");
        let verb = if entries.len() == 1 {
            "covers"
        } else {
            "cover"
        };
        report = report.note(Tone::Plain, format!("{before} {verb} {after}."));
    } else {
        let shown = format::number(NETWORK_LIMIT as u64);
        let text = format!("The text contains only the first {shown} networks.");
        report = report.note(Tone::Caution, text);
    }
    report.push(Text::new("Networks", content, Language::Plain, "networks"));
    let overlaps = overlaps(&entries, control)?;
    if overlaps.is_empty() {
        return Ok(report);
    }
    if overlaps.len() > ROW_LIMIT {
        let shown = format::number(ROW_LIMIT as u64);
        let text = format!("The table shows only the first {shown} overlaps.");
        report = report.note(Tone::Caution, text);
    }
    let rows = overlaps.iter().take(ROW_LIMIT).map(Overlap::row).collect();
    Ok(report.with(Table {
        title: "Overlaps".to_owned(),
        columns: vec![
            Column::number("Line"),
            Column::code("Entry"),
            Column::new("Relation"),
            Column::code("Other entry"),
            Column::number("Other line"),
        ],
        rows,
    }))
}

/// An entry that shares addresses with an entry before it.
struct Overlap<'a> {
    entry: &'a Entry<'a>,
    other: &'a Entry<'a>,
}

impl Overlap<'_> {
    fn relation(&self) -> &'static str {
        let (span, other) = (self.entry.span, self.other.span);
        if span == other {
            "Equal to"
        } else if span.last <= other.last {
            "Inside"
        } else {
            "Shares addresses with"
        }
    }

    fn row(&self) -> Vec<Cell> {
        let line = |line: usize| Cell::ordered(line.to_string(), line as f64);
        vec![
            line(self.entry.line),
            self.entry.text.into(),
            self.relation().into(),
            self.other.text.into(),
            line(self.other.line),
        ]
    }
}

/// Returns each entry that shares addresses with another entry. Large entries are first,
/// so the other entry is the one that reaches the highest address.
fn overlaps<'a>(entries: &'a [Entry<'a>], control: &Control) -> Result<Vec<Overlap<'a>>, Problem> {
    let mut sorted: Vec<_> = entries.iter().collect();
    sorted.sort_by_key(|entry| {
        let Span {
            family,
            first,
            last,
        } = entry.span;
        (family, first, std::cmp::Reverse(last))
    });
    let mut overlaps = Vec::new();
    let mut widest: Option<&Entry<'_>> = None;
    for (index, entry) in sorted.into_iter().enumerate() {
        if index % CHECK_INTERVAL == 0 {
            control.check()?;
        }
        let other = widest.filter(|other| other.span.family == entry.span.family);
        if let Some(other) = other.filter(|other| entry.span.first <= other.span.last) {
            overlaps.push(Overlap { entry, other });
        }
        if other.is_none_or(|other| entry.span.last > other.span.last) {
            widest = Some(entry);
        }
    }
    Ok(overlaps)
}
