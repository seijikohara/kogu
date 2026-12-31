//! The tool that compares, sorts, and joins lists.

mod order;

use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
};

use kogu_tool::{
    Cell, Choice, Column, Control, Fact, Field, Group, Info, Input, Language, Problem, Report,
    Table, Tone, Tool, Trigger, format,
};

use crate::outcome::{self, ROWS_LIMIT};
use order::Order;

static INFO: Info = Info {
    id: "lists",
    name: "Lists",
    summary: "Compare, sort, and clean lists",
    group: Group::Text,
    keywords: &[
        "sort",
        "unique",
        "duplicates",
        "dedupe",
        "intersection",
        "union",
        "difference",
        "shuffle",
        "join",
        "split",
        "lines",
        "comma",
    ],
    icon: "list-checks",
    contacts: None,
};

const COMPARE: &str = "compare";
const CLEAN: &str = "clean";
const JOIN: &str = "join";
const MODES: &[Choice] = &[
    Choice::new(COMPARE, "Compare"),
    Choice::new(CLEAN, "Clean"),
    Choice::new(JOIN, "Join and split"),
];

const SHUFFLE: &str = "shuffle";
const ORDERS: &[Choice] = &[
    Choice::new("keep", "Keep"),
    Choice::new("ascending", "A to Z"),
    Choice::new("descending", "Z to A"),
    Choice::new("natural", "Natural"),
    Choice::new(SHUFFLE, "Shuffle"),
    Choice::new("reverse", "Reverse"),
];

const SPLIT: &str = "split";
const TASKS: &[Choice] = &[
    Choice::new(JOIN, "Join lines"),
    Choice::new(SPLIT, "Split into lines"),
];
const FIRST_SEPARATOR: &str = ", ";
const SEPARATORS: &[&str] = &[", ", ",", ";", " ", " | ", "\\t", "\\n"];
const QUOTES: &[&str] = &["'", "\"", "`", "- "];

/// The number of lines between two checks for a canceled run.
const CHECK_INTERVAL: usize = 1_024;

/// Compares, sorts, and joins lists.
#[derive(Debug)]
pub struct Lists;

impl Tool for Lists {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn modes(&self) -> &'static [Choice] {
        MODES
    }

    fn fields(&self, input: &Input) -> Vec<Field> {
        let trims = Field::switch("trims", "Trim the lines", true);
        match input.mode() {
            CLEAN => vec![
                Field::content("source", "List", Language::Plain).hint("Type one entry per line"),
                Field::choice("order", "Order", ORDERS),
                Field::switch("removes_duplicates", "Remove duplicates", true),
                trims,
                Field::switch("counts", "Count equal lines", false),
            ],
            JOIN => vec![
                Field::content("source", "List", Language::Plain)
                    .hint("Type one entry per line, or a text with separators"),
                Field::line("separator", "Separator")
                    .prefill(FIRST_SEPARATOR)
                    .help("The forms \\t and \\n are a tab and a line end.")
                    .suggest(SEPARATORS)
                    .optional(),
                Field::line("prefix", "Before each entry")
                    .hint("Type a text, such as '")
                    .suggest(QUOTES)
                    .optional(),
                Field::line("suffix", "After each entry")
                    .hint("Type a text, such as '")
                    .suggest(QUOTES)
                    .optional(),
                Field::choice("task", "Task", TASKS),
                trims,
            ],
            _ => vec![
                Field::content("source", "First list", Language::Plain)
                    .hint("Type one entry per line"),
                Field::content("other", "Second list", Language::Plain)
                    .hint("Type one entry per line"),
                Field::switch("ignores_case", "Ignore case", false),
                trims,
            ],
        }
    }

    fn trigger(&self, input: &Input) -> Trigger {
        if input.mode() == CLEAN && input.choice("order") == SHUFFLE {
            Trigger::Again { label: "Shuffle" }
        } else {
            Trigger::Live
        }
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        match input.mode() {
            CLEAN => clean(input, control),
            JOIN => join(input, control),
            _ => compare(input, control),
        }
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        let input = Input::new(mode);
        Some(match mode {
            CLEAN => input
                .with("source", "item 10\nitem 2\nitem 1\nitem 2\n\n  item 3\n")
                .with_choice("order", "natural")
                .with("counts", true),
            JOIN => input
                .with("source", "Alice\nBob\nCarol\n")
                .with("prefix", "'")
                .with("suffix", "'"),
            _ => input
                .with("source", "apple\nbanana\ncherry\ngrape\n")
                .with("other", "banana\ngrape\nlemon\n"),
        })
    }
}

/// Returns the lines of a text. With `trims`, the result has no empty lines and no spaces
/// around the lines.
fn entries(text: &str, trims: bool) -> Vec<&str> {
    if trims {
        let lines = text.lines().map(str::trim);
        lines.filter(|line| !line.is_empty()).collect()
    } else {
        text.lines().collect()
    }
}

/// Returns the line end of a text. A text with one line gets a line feed.
fn line_end(text: &str) -> &'static str {
    match text.find('\n') {
        Some(index) if text[..index].ends_with('\r') => "\r\n",
        _ => "\n",
    }
}

/// Returns the lines as a text with a line end after each line.
fn write<S: AsRef<str>>(lines: &[S], end: &str) -> String {
    let mut text = String::new();
    for line in lines {
        text.push_str(line.as_ref());
        text.push_str(end);
    }
    text
}

fn count(number: usize) -> String {
    format::number(number as u64)
}

/// A list without duplicates in its order.
struct Set<'a> {
    /// The value for the comparison and the first line with it.
    entries: Vec<(Cow<'a, str>, &'a str)>,
    keys: HashSet<Cow<'a, str>>,
    /// The number of lines.
    length: usize,
}

impl<'a> Set<'a> {
    fn new(text: &'a str, trims: bool, ignores_case: bool) -> Self {
        let mut set = Self {
            entries: Vec::new(),
            keys: HashSet::new(),
            length: 0,
        };
        for line in entries(text, trims) {
            if line.is_empty() {
                continue;
            }
            set.length += 1;
            let key = if ignores_case {
                Cow::Owned(line.to_lowercase())
            } else {
                Cow::Borrowed(line)
            };
            if set.keys.insert(key.clone()) {
                set.entries.push((key, line));
            }
        }
        set
    }

    /// Returns the entries that the other set contains or does not contain.
    fn filter(&self, other: &Self, is_common: bool) -> Vec<&'a str> {
        let entries = self.entries.iter();
        entries
            .filter(|(key, _)| other.keys.contains(key) == is_common)
            .map(|(_, line)| *line)
            .collect()
    }

    /// Returns the number of lines, and the number of the duplicates.
    fn fact(&self, name: &str) -> Fact {
        let fact = Fact::new(name, count(self.length));
        match self.length - self.entries.len() {
            0 => fact,
            duplicates => fact.note(format::count(duplicates, "duplicate")),
        }
    }
}

fn compare(input: &Input, control: &Control) -> Result<Report, Problem> {
    let (trims, ignores_case) = (input.is_on("trims"), input.is_on("ignores_case"));
    let source = outcome::read(input, "source")?;
    let other = outcome::read(input, "other")?;
    let (source, first_mark) = outcome::split_mark(&source);
    let (other, second_mark) = outcome::split_mark(&other);
    let first = Set::new(source, trims, ignores_case);
    control.check()?;
    let second = Set::new(other, trims, ignores_case);
    control.check()?;
    let only_first = first.filter(&second, false);
    let only_second = second.filter(&first, false);
    let both = first.filter(&second, true);
    let mut all: Vec<_> = first.entries.iter().map(|(_, line)| *line).collect();
    all.extend(&only_second);

    let mut report = Report::new();
    if all.is_empty() {
        return Ok(report.note(Tone::Plain, "Both lists are empty."));
    }
    if only_first.is_empty() && only_second.is_empty() {
        report = report.note(Tone::Good, "Both lists contain the same entries.");
    } else if both.is_empty() {
        report = report.note(Tone::Plain, "The lists have no common entry.");
    }
    let mark = match (first_mark, second_mark) {
        (true, true) => Some("Both lists start with a byte order mark."),
        (true, false) => Some("Only the first list starts with a byte order mark."),
        (false, true) => Some("Only the second list starts with a byte order mark."),
        (false, false) => None,
    };
    if let Some(mark) = mark {
        report = report.note(Tone::Plain, mark);
    }
    let results = [
        ("Only in the first list", only_first, "only-first"),
        ("Only in the second list", only_second, "only-second"),
        ("In both lists", both, "both"),
        ("In one or both lists", all, "all"),
    ];
    let mut facts = vec![first.fact("First list"), second.fact("Second list")];
    facts.extend(
        results
            .iter()
            .map(|(title, lines, _)| Fact::new(*title, count(lines.len()))),
    );
    report = report.facts("Entries", facts);
    let end = line_end(source);
    for (title, lines, file_name) in results {
        if !lines.is_empty() {
            let text = write(&lines, end);
            outcome::push_text(&mut report, title, text, Language::Plain, file_name);
        }
    }
    Ok(report)
}

fn clean(input: &Input, control: &Control) -> Result<Report, Problem> {
    let source = outcome::read(input, "source")?;
    let (source, has_mark) = outcome::split_mark(&source);
    let line_count = source.lines().count();
    let mut lines = entries(source, input.is_on("trims"));
    let empty = line_count - lines.len();
    let present = lines.len();
    let counts = input
        .is_on("counts")
        .then(|| count_table(&lines, control))
        .transpose()?;
    control.check()?;
    if input.is_on("removes_duplicates") {
        let mut seen = HashSet::new();
        lines.retain(|line| seen.insert(*line));
    }
    let duplicates = present - lines.len();
    let order = match input.choice("order") {
        "ascending" => Order::Ascending,
        "descending" => Order::Descending,
        "natural" => Order::Natural,
        SHUFFLE => Order::Shuffle,
        "reverse" => Order::Reverse,
        _ => Order::Keep,
    };
    order::sort(&mut lines, order);
    control.check()?;
    let end = line_end(source);
    let mut text = write(&lines, end);
    if !source.ends_with('\n') {
        // The result has a line end after its last line only if the source has one.
        text.truncate(text.len().saturating_sub(end.len()));
    }
    let mut facts = vec![Fact::new("Lines", count(lines.len()))];
    if duplicates > 0 {
        facts.push(Fact::new("Removed duplicates", count(duplicates)));
    }
    if empty > 0 {
        facts.push(Fact::new("Removed empty lines", count(empty)));
    }
    let mut report = outcome::note_mark(Report::new(), has_mark);
    outcome::push_text(&mut report, "List", text, Language::Plain, "list");
    report = report.facts("Information", facts);
    if let Some((table, length)) = counts {
        if length > ROWS_LIMIT {
            let limit = count(ROWS_LIMIT);
            let text = format!("The table contains only the {limit} most frequent lines.");
            report = report.note(Tone::Caution, text);
        }
        report.push(table);
    }
    Ok(report)
}

/// Returns a table with the number of each line, and the number of different lines. The
/// most frequent line is the first one.
fn count_table(lines: &[&str], control: &Control) -> Result<(Table, usize), Problem> {
    let mut numbers: HashMap<&str, usize> = HashMap::new();
    let mut different = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if index % CHECK_INTERVAL == 0 {
            control.check()?;
        }
        let number = numbers.entry(line).or_insert(0);
        if *number == 0 {
            different.push(*line);
        }
        *number += 1;
    }
    different.sort_by_key(|line| std::cmp::Reverse(numbers[line]));
    let rows = different.iter().take(ROWS_LIMIT).map(|line| {
        let number = numbers[line];
        vec![
            Cell::ordered(count(number), number as f64),
            Cell::from(*line),
        ]
    });
    let table = Table {
        title: "Equal lines".to_owned(),
        columns: vec![Column::number("Count"), Column::new("Line")],
        rows: rows.collect(),
    };
    Ok((table, different.len()))
}

/// Replaces the escapes for a tab, for the ends of lines, and for a backslash.
fn unescape(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            result.push(character);
            continue;
        }
        match characters.next() {
            Some('t') => result.push('\t'),
            Some('n') => result.push('\n'),
            Some('r') => result.push('\r'),
            Some('\\') | None => result.push('\\'),
            Some(other) => result.extend(['\\', other]),
        }
    }
    result
}

/// Returns the text between two entries. With `trims`, "a, b,c" has three entries, so the
/// spaces of the separator do not count.
fn split_separator(separator: &str, trims: bool) -> Result<&str, Problem> {
    let short = separator.trim();
    match separator {
        "" => Err(Problem::new("The separator is empty.")
            .hint("Type the text between two entries.")
            .in_field("separator")),
        _ if trims && !short.is_empty() => Ok(short),
        _ => Ok(separator),
    }
}

fn join(input: &Input, control: &Control) -> Result<Report, Problem> {
    let source = outcome::read(input, "source")?;
    let (source, has_mark) = outcome::split_mark(&source);
    let trims = input.is_on("trims");
    let splits = input.choice("task") == SPLIT;
    let separator = unescape(input.text("separator"));
    let prefix = unescape(input.text("prefix"));
    let suffix = unescape(input.text("suffix"));
    let parts: Vec<&str> = if splits {
        // The last line end of the text is no part of the last entry.
        let source = source.strip_suffix('\n').unwrap_or(source);
        let source = source.strip_suffix('\r').unwrap_or(source);
        let parts = source.split(split_separator(&separator, trims)?);
        if trims {
            let parts = parts.map(str::trim);
            parts.filter(|part| !part.is_empty()).collect()
        } else {
            parts.collect()
        }
    } else {
        entries(source, trims)
    };
    control.check()?;
    let entries: Vec<_> = parts
        .iter()
        .map(|part| format!("{prefix}{part}{suffix}"))
        .collect();
    let text = if splits {
        write(&entries, "\n")
    } else {
        entries.join(&separator)
    };
    let title = if splits { "Lines" } else { "Joined text" };
    let mut report = outcome::note_mark(Report::new(), has_mark);
    outcome::push_text(&mut report, title, text, Language::Plain, "list");
    let facts = vec![Fact::new("Entries", count(entries.len()))];
    Ok(report.facts("Information", facts))
}

#[cfg(test)]
mod tests;
