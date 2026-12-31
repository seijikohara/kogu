//! Shows the keys of a source.

use kogu_tool::{Cell, Column, Control, Fact, Input, Problem, Report, Table, Tone, format};

use super::{
    PASSPHRASE,
    entry::{self, Entries, Entry},
};

/// The longest text or file, in bytes. A line with an RSA key has some 500 bytes.
const SOURCE_LIMIT: u64 = 20_000_000;
/// The highest number of rows that the window shows.
const ROW_LIMIT: usize = 100_000;
/// The number of lines that a sentence lists.
const LISTED_LINES: usize = 10;

/// Returns the text of a cell.
type Value = fn(&Entry) -> &str;

/// Reads the source of the form.
///
/// # Errors
///
/// Returns a problem if the source contains no readable key, or if the passphrase is wrong.
pub fn read(input: &Input, control: &Control) -> Result<Report, Problem> {
    let text = input.content("source").text(SOURCE_LIMIT)?;
    let found = entry::find(&text, input.text(PASSPHRASE), control)?;
    match found.entries.as_slice() {
        [] => Err(no_key(&text, &found)),
        [entry] => Ok(one(entry, &found)),
        entries => Ok(several(entries, &found)),
    }
}

fn no_key(text: &str, found: &Entries) -> Problem {
    if let Some((_, place)) = found.damaged.first() {
        return entry::damaged().in_field("source").at(place.clone());
    }
    let hint = if text.contains("BEGIN SSH2 PUBLIC KEY") {
        "Convert the key with `ssh-keygen -i -f <file>` first."
    } else {
        "Paste a line that starts with a type such as ssh-ed25519, or a private key of OpenSSH."
    };
    Problem::new("The source contains no SSH key.")
        .hint(hint)
        .in_field("source")
}

fn one(entry: &Entry, found: &Entries) -> Report {
    let mut report = Report::new();
    let mut facts = vec![Fact::new("Type", entry.kind())];
    let length = entry
        .bits()
        .map(|bits| Fact::new("Length", format!("{bits} bits")));
    let weakness = entry.weakness();
    facts.extend(length.map(|fact| match weakness {
        Some(_) => fact.tone(Tone::Caution),
        None => fact,
    }));
    if let Some(weakness) = weakness {
        report = report.note(Tone::Caution, weakness);
    }
    let comment = entry.comment.as_deref().filter(|text| !text.is_empty());
    facts.extend(comment.map(|comment| Fact::new("Comment", comment)));
    facts.push(match entry.private {
        Some(_) => Fact::new("Contains", "Private key"),
        None => Fact::new("Contains", "Public key"),
    });
    if let Some(private) = &entry.private {
        facts.push(match &private.encryption {
            Some((method, note)) => Fact::new("Encryption", method).note(note),
            None => Fact::new("Encryption", "None").note("whoever has the file can use the key"),
        });
        if private.is_unlocked {
            report = report.note(Tone::Good, "The passphrase is correct.");
        } else if private.encryption.is_some() {
            report = report.note(
                Tone::Plain,
                "The comment is encrypted. Type the passphrase to see it.",
            );
        }
    }
    for (name, value) in [("Options", &entry.options), ("Hosts", &entry.hosts)] {
        if !value.is_empty() {
            facts.push(Fact::new(name, value));
        }
    }
    facts.push(Fact::new("SHA-256 fingerprint", entry.sha256()));
    facts.extend(entry.md5().map(|md5| Fact::new("MD5 fingerprint", md5)));
    with_damaged(report, found).facts("Key", facts)
}

fn several(entries: &[Entry], found: &Entries) -> Report {
    let mut report = Report::new();
    let weak = entries
        .iter()
        .filter(|entry| entry.weakness().is_some())
        .count();
    if weak > 0 {
        let verb = if weak == 1 { "is" } else { "are" };
        report = report.note(
            Tone::Caution,
            format!(
                "{} {verb} weak. DSA and RSA with less than 2048 bits are not safe.",
                format::count(weak, "key")
            ),
        );
    }
    report = with_damaged(report, found);
    if entries.len() > ROW_LIMIT {
        report = report.note(
            Tone::Caution,
            format!(
                "The table contains the first {} of {}.",
                format::number(ROW_LIMIT as u64),
                format::count(entries.len(), "key")
            ),
        );
    }

    // A column without a value has no use.
    let has = |value: Value| entries.iter().any(|entry| !value(entry).is_empty());
    let optional: Vec<(&str, Value)> = [
        ("Hosts", (|entry| &entry.hosts) as Value),
        ("Options", |entry| &entry.options),
        ("Comment", |entry| entry.comment.as_deref().unwrap_or("")),
    ]
    .into_iter()
    .filter(|(_, value)| has(*value))
    .collect();
    let mut columns = vec![
        Column::number("Line"),
        Column::new("Type"),
        Column::number("Length"),
    ];
    columns.extend(optional.iter().map(|(title, _)| Column::new(*title)));
    columns.push(Column::code("SHA-256 fingerprint"));
    let rows = entries.iter().take(ROW_LIMIT).map(|entry| {
        let tone = match entry.weakness() {
            Some(_) => Tone::Caution,
            None => Tone::Plain,
        };
        let length = match entry.bits() {
            Some(bits) => Cell::ordered(bits.to_string(), f64::from(bits)),
            None => Cell::default(),
        };
        let mut row = vec![
            Cell::ordered(entry.line.to_string(), entry.line as f64),
            Cell::from(entry.kind()),
            length.tone(tone),
        ];
        row.extend(optional.iter().map(|(_, value)| Cell::from(value(entry))));
        row.push(Cell::from(entry.sha256()));
        row
    });
    let rows = rows.collect();
    report.with(Table {
        title: format::count(entries.len(), "key"),
        columns,
        rows,
    })
}

/// Lists the lines with a damaged key.
fn with_damaged(report: Report, found: &Entries) -> Report {
    let lines: Vec<_> = found
        .damaged
        .iter()
        .take(LISTED_LINES)
        .map(|(line, _)| line.to_string())
        .collect();
    let text = match (lines.as_slice(), found.damaged.len()) {
        ([], _) => return report,
        ([line], _) => format!("Line {line} contains no readable key."),
        (lines, count) if count > lines.len() => format!(
            "{count} lines contain no readable key. The first ones are {}.",
            lines.join(", ")
        ),
        (lines, _) => format!("The lines {} contain no readable key.", lines.join(", ")),
    };
    report.note(Tone::Caution, text)
}
