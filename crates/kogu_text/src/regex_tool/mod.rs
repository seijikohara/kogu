//! The tool that tests, explains, and uses regular expressions.

mod engine;
mod escape;
mod pattern;
mod replacement;
mod search;
mod syntax;

use std::{sync::Arc, time::Duration};

use kogu_tool::{
    Cell, Choice, Clip, Column, Confidence, Control, Field, Group, Info, Input, Language, Mark,
    Marks, Problem, Recognition, Report, Table, Tone, Tool, Tree, TreeNode, format, place,
};

use crate::outcome;
use engine::{BACKTRACKING_TEXT_LIMIT, Engine};
use pattern::Flags;
use replacement::Replacement;
use search::{Groups, Stop};
use syntax::Node;

static INFO: Info = Info {
    id: "regex",
    name: "Regular Expression",
    summary: "Test, explain, and replace with regular expressions",
    group: Group::Text,
    keywords: &[
        "regex", "regexp", "pattern", "match", "replace", "pcre", "re2", "grep",
    ],
    icon: "regex",
    contacts: None,
};

const BACKTRACKING: &str = "backtracking";
const LINEAR: &str = "linear";
const ENGINES: &[Choice] = &[
    Choice::new(BACKTRACKING, "Backtracking"),
    Choice::new(LINEAR, "Linear time"),
];

/// The time for the search in the text.
const TIME_LIMIT: Duration = Duration::from_millis(800);
/// The number of matches in the table and in the colored text.
const SHOWN_MATCHES: usize = 10_000;
/// The longest text after the replacement, in bytes. A replacement can repeat its groups.
const REPLACED_LIMIT: usize = 100_000_000;
/// The number of characters in a cell of the table.
const CELL_LIMIT: usize = 1_000;
/// The longest pattern that the start page recognizes, in bytes.
const RECOGNIZED_LENGTH: usize = 1_000;

/// Tests, explains, and uses regular expressions.
#[derive(Debug)]
pub struct Regex;

impl Tool for Regex {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn fields(&self, _: &Input) -> Vec<Field> {
        vec![
            Field::line("pattern", "Pattern").hint("Type a pattern, such as \\d+ or /\\d+/i"),
            Field::content("source", "Text", Language::Plain)
                .hint("Type the text to search, or drop a file"),
            Field::line("replacement", "Replacement")
                .hint("Type a text, such as $1 or ${name}")
                .help(
                    "The forms $1, ${name}, $<name>, and \\1 insert a group. The form ${} removes \
                     the matches.",
                )
                .optional(),
            Field::choice("engine", "Engine", ENGINES),
            Field::switch("ignores_case", "Ignore case", false),
            Field::switch("is_multiline", "Multiline", false),
            Field::switch("dot_matches_newline", "Dot matches line ends", false),
            Field::switch("ignores_whitespace", "Ignore spaces in the pattern", false),
        ]
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        run(input, control)
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Text(text) = clip else {
            return None;
        };
        if text.len() > RECOGNIZED_LENGTH {
            return None;
        }
        let slashed = pattern::read_slashed(text)?;
        let body = &text[slashed.place];
        let has_sign = body.contains([
            '\\', '^', '$', '*', '+', '?', '(', ')', '[', ']', '{', '}', '|',
        ]);
        // A comment in a program also has two slashes.
        if !has_sign || body.starts_with(['*', '/']) || body.contains('\n') {
            return None;
        }
        let description = match slashed.letters {
            "" => "Regular expression".to_owned(),
            letters => format!("Regular expression with the flags {letters}"),
        };
        let input = Input::new("").with("pattern", text);
        Some(Recognition::new(Confidence::Likely, description, input))
    }

    fn receive(&self, text: &Arc<str>) -> Option<Input> {
        Some(Input::new("").with("source", text))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        let text = "\
2026-12-31 09:15 GET https://example.com/index.html
2026-12-31 09:16 GET https://shop.example.com/cart?id=42
2026-12-31 09:18 POST https://example.com/login
";
        let pattern = "(?<date>\\d{4}-\\d{2}-\\d{2}) \\S+ (GET|POST) https?://(?<host>[^/\\s]+)";
        let input = Input::new(mode)
            .with("pattern", pattern)
            .with("source", text);
        Some(input.with("replacement", "${host} on $<date>"))
    }
}

fn run(input: &Input, control: &Control) -> Result<Report, Problem> {
    let mut flags = Flags {
        ignores_case: input.is_on("ignores_case"),
        is_multiline: input.is_on("is_multiline"),
        dot_matches_newline: input.is_on("dot_matches_newline"),
        ignores_whitespace: input.is_on("ignores_whitespace"),
    };
    let typed = input.text("pattern");
    let mut start = 0;
    let mut pattern = typed;
    if let Some(slashed) = pattern::read_slashed(typed) {
        flags.add(slashed.letters);
        start = slashed.place.start;
        pattern = &typed[slashed.place];
    }
    let engine = if input.choice("engine") == LINEAR {
        Engine::Linear
    } else {
        Engine::Backtracking
    };
    let text = outcome::read(input, "source")?;
    let (text, has_mark) = outcome::split_mark(&text);
    let text: Arc<str> = Arc::from(text);
    if engine == Engine::Backtracking && text.len() > BACKTRACKING_TEXT_LIMIT {
        let limit = format::bytes(BACKTRACKING_TEXT_LIMIT as u64);
        let message = format!("The text is longer than {limit}, the limit of the engine.");
        return Err(Problem::new(message)
            .hint("Select the engine Linear time, or use a shorter text.")
            .in_field("source"));
    }
    let compiled = engine::compile(pattern, flags, engine, text.len()).map_err(|problem| {
        let place = problem.place.clone();
        let problem = problem.in_field("pattern");
        match place {
            Some(place) => problem.at(place.start + start..place.end + start),
            None => problem,
        }
    })?;
    let replacement = match input.text("replacement") {
        "" => None,
        replacement => Some(Replacement::parse(replacement, &compiled.names)?),
    };
    let found = compiled.find(&text, TIME_LIMIT, control)?;
    control.check()?;

    let nodes = syntax::parse(pattern, flags, engine == Engine::Backtracking);
    let count = found.matches.len();
    let mut report = Report::new();
    if let Some(stop) = &found.stop {
        report = stop_note(report, stop, &text);
    }
    report = report.note(
        Tone::Plain,
        match count {
            _ if found.stop.is_some() => {
                format!("The search found {}.", matches_text(count))
            }
            0 => "The text has no match.".to_owned(),
            _ => format!("The text has {}.", matches_text(count)),
        },
    );
    if engine == Engine::Backtracking
        && let Some(node) = syntax::find_ambiguous(&nodes)
    {
        let source = &node.source;
        report = report.note(
            Tone::Caution,
            format!(
                "The part {source} repeats a repetition. Engines with backtracking, such as the \
                 ones of PCRE, Java, and JavaScript, can need a very long time for it."
            ),
        );
    }
    for difference in syntax::differences(&nodes, text.ends_with('\n')) {
        report = report.note(Tone::Caution, difference);
    }
    if count > SHOWN_MATCHES {
        let limit = format::number(SHOWN_MATCHES as u64);
        let text = format!("The colors and the table contain only the first {limit} matches.");
        report = report.note(Tone::Caution, text);
    }
    report = outcome::note_mark(report, has_mark);
    let shown = &found.matches[..count.min(SHOWN_MATCHES)];
    report.push(Marks {
        title: "Matches".to_owned(),
        content: text.to_string(),
        marks: marks(shown, &compiled.names),
    });
    if let Some(replacement) = replacement {
        let replaced = replace(&text, &found.matches, &replacement, control)?;
        let title = "Replaced text";
        outcome::push_text(&mut report, title, replaced, Language::Plain, "replaced");
    }
    if count > 0 {
        report.push(table(&text, shown, &compiled.names));
    }
    report.push(Tree {
        title: "Explanation".to_owned(),
        roots: nodes.into_iter().map(tree_node).collect(),
    });
    Ok(report)
}

fn matches_text(count: usize) -> String {
    match count {
        1 => "1 match".to_owned(),
        _ => format!("{} matches", format::number(count as u64)),
    }
}

/// Adds the reason why a search has no complete result.
fn stop_note(report: Report, stop: &Stop, text: &str) -> Report {
    let place = |offset: usize| {
        let (line, column) = place::line_and_column(text, offset);
        let number = |number: usize| format::number(number as u64);
        format!("line {}, column {}", number(line), number(column))
    };
    match stop {
        Stop::Steps {
            place: offset,
            limit,
        } => report.note(
            Tone::Bad,
            format!(
                "The pattern is extremely slow for the text. The search stopped at {} after {} \
                 steps.",
                place(*offset),
                format::number(*limit as u64)
            ),
        ),
        Stop::Memory(offset) => report.note(
            Tone::Bad,
            format!(
                "The pattern needs too much memory for the text. The search stopped at {}.",
                place(*offset)
            ),
        ),
        Stop::Time(offset) => report.note(
            Tone::Bad,
            format!(
                "The pattern is slow for the text. The search stopped at {} after {}.",
                place(*offset),
                format::duration(TIME_LIMIT)
            ),
        ),
        Stop::Count(offset) => report.note(
            Tone::Caution,
            format!(
                "The text has too many matches. The search stopped at {}.",
                place(*offset)
            ),
        ),
    }
}

fn group_name(names: &[Option<String>], index: usize) -> String {
    match names.get(index).and_then(Option::as_ref) {
        Some(name) => format!("Group {index}: {name}"),
        None => format!("Group {index}"),
    }
}

/// Returns the colored parts. Each part is inside the part before it or after it.
fn marks(matches: &[Groups], names: &[Option<String>]) -> Vec<Mark> {
    let mut marks: Vec<Mark> = Vec::new();
    for (number, groups) in matches.iter().enumerate() {
        let Some(Some(range)) = groups.first() else {
            continue;
        };
        let first = marks.len();
        let places = groups.iter().enumerate().skip(1);
        let mut inner: Vec<_> = places
            .filter_map(|(index, group)| Some((index, group.clone()?)))
            .filter(|(_, group)| {
                !group.is_empty() && range.start <= group.start && group.end <= range.end
            })
            .collect();
        inner.sort_by_key(|(index, group)| (group.start, std::cmp::Reverse(group.end), *index));
        if !range.is_empty() {
            marks.push(Mark {
                range: range.clone(),
                color: 0,
                label: format!("Match {}", format::number(number as u64 + 1)),
            });
        }
        for (index, group) in inner {
            // A group in a look-around can cross another group.
            let is_crossed = marks[first..].iter().any(|mark| {
                mark.range.start < group.start
                    && group.start < mark.range.end
                    && mark.range.end < group.end
            });
            if !is_crossed {
                marks.push(Mark {
                    range: group,
                    color: index,
                    label: group_name(names, index),
                });
            }
        }
    }
    marks
}

fn table(text: &str, matches: &[Groups], names: &[Option<String>]) -> Table {
    let mut columns = vec![
        Column::number("Match"),
        Column::number("Line"),
        Column::number("Column"),
        Column::code("Text"),
    ];
    columns.extend((1..names.len()).map(|index| Column::code(group_name(names, index))));
    let (mut line, mut column, mut position) = (1_usize, 1_usize, 0);
    let rows = matches.iter().enumerate().map(|(index, groups)| {
        let start = groups
            .first()
            .cloned()
            .flatten()
            .map_or(0, |range| range.start);
        // A match can start before the end of the last one because of `\K`.
        if start >= position {
            for character in text[position..start].chars() {
                column += 1;
                if character == '\n' {
                    (line, column) = (line + 1, 1);
                }
            }
            position = start;
        }
        let number = |number: usize| Cell::ordered(format::number(number as u64), number as f64);
        let mut row = vec![number(index + 1), number(line), number(column)];
        row.extend(groups.iter().map(|group| {
            let text = group.as_ref().map_or("", |group| &text[group.clone()]);
            Cell::from(short(text))
        }));
        row
    });
    Table {
        title: "Matches".to_owned(),
        rows: rows.collect(),
        columns,
    }
}

/// Returns the start of a long text.
fn short(text: &str) -> String {
    match text.char_indices().nth(CELL_LIMIT) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

fn replace(
    text: &str,
    matches: &[Groups],
    replacement: &Replacement,
    control: &Control,
) -> Result<String, Problem> {
    let mut result = String::with_capacity(text.len());
    let mut end = 0;
    for (index, groups) in matches.iter().enumerate() {
        if index % 1_024 == 0 {
            control.check()?;
        }
        let Some(Some(range)) = groups.first() else {
            continue;
        };
        if range.start < end {
            continue;
        }
        result.push_str(&text[end..range.start]);
        replacement.write(text, groups, &mut result);
        if result.len() > REPLACED_LIMIT {
            let limit = format::bytes(REPLACED_LIMIT as u64);
            return Err(
                Problem::new(format!("The replaced text is longer than {limit}."))
                    .hint("Use a shorter replacement.")
                    .in_field("replacement"),
            );
        }
        end = range.end;
    }
    result.push_str(&text[end..]);
    Ok(result)
}

fn tree_node(node: Node) -> TreeNode {
    TreeNode {
        label: node.phrase,
        detail: node.source,
        children: node.children.into_iter().map(tree_node).collect(),
        ..TreeNode::default()
    }
}

#[cfg(test)]
mod tests;
