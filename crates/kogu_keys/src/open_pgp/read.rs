//! Shows the keys of a source.

use std::fmt;

use kogu_tool::{Cell, Column, Control, Fact, Input, Problem, Report, Table, Tone, format};
use pgp::composed::PublicOrSecret;

use super::key::{Key, Part, Private, Protection, State};
use crate::{clock::Clock, pem};

/// The longest text or file, in bytes. The keys of most people have less than 100 kB.
const SOURCE_LIMIT: u64 = 20_000_000;
/// The highest number of rows that the window shows.
const ROW_LIMIT: usize = 100_000;

/// The labels of the blocks with a key.
const PUBLIC_LABEL: &str = "PGP PUBLIC KEY BLOCK";
const PRIVATE_LABEL: &str = "PGP PRIVATE KEY BLOCK";
/// The mark at the start of a file such as `pubring.kbx`, after the length and the type.
const KEYBOX_MARK: &[u8] = b"KBXf";
const KEYBOX_MARK_PLACE: usize = 8;

/// Reads the source of the form.
///
/// # Errors
///
/// Returns a problem if the source contains no readable key.
pub fn read(input: &Input, control: &Control) -> Result<Report, Problem> {
    let bytes = input.content("source").bytes(SOURCE_LIMIT)?;
    show(&bytes, &Clock::system(), control)
}

/// Shows the keys as they are at the time of `clock`.
///
/// # Errors
///
/// Returns a problem if the bytes contain no readable key.
pub fn show(bytes: &[u8], clock: &Clock, control: &Control) -> Result<Report, Problem> {
    let found = find(bytes, control)?;
    let mut keys = Vec::new();
    for key in &found.keys {
        keys.push(Key::new(key, control)?);
    }
    let mut report = match keys.as_slice() {
        [key] => one(key, clock),
        keys => several(keys, clock),
    };
    if found.damaged > 0 {
        let verb = if found.damaged == 1 {
            "contains"
        } else {
            "contain"
        };
        let blocks = format::count(found.damaged, "block");
        report = report.note(Tone::Caution, format!("{blocks} {verb} no readable key."));
    }
    Ok(report)
}

/// The keys of a source.
pub struct Found {
    /// The list has at least one key.
    pub keys: Vec<PublicOrSecret>,
    /// The number of blocks without a readable key.
    damaged: usize,
}

/// The library writes the private numbers of unusual keys, so the output contains only the
/// number of the keys.
impl fmt::Debug for Found {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Found")
            .field("keys", &self.keys.len())
            .field("damaged", &self.damaged)
            .finish()
    }
}

/// Finds the keys of a text or of a binary file.
///
/// # Errors
///
/// Returns a problem if the bytes contain no readable key.
pub fn find(bytes: &[u8], control: &Control) -> Result<Found, Problem> {
    // A comment in another encoding does not change the block.
    let text = String::from_utf8_lossy(bytes);
    let blocks = pem::blocks(&text).into_iter();
    let blocks: Vec<_> = blocks
        .filter(|block| [PUBLIC_LABEL, PRIVATE_LABEL].contains(&block.label))
        .collect();
    if blocks.is_empty() {
        // The first byte of a packet has its highest bit, and no UTF-8 text is a packet.
        let is_binary = std::str::from_utf8(bytes).is_err();
        if !is_binary || bytes.get(KEYBOX_MARK_PLACE..).is_some_and(is_keybox) {
            return Err(no_key(bytes));
        }
        let keys = keys(bytes, control)?;
        let keys = keys.map_err(|()| damaged().in_field("source"))?;
        if keys.is_empty() {
            return Err(no_key(bytes));
        }
        return Ok(Found { keys, damaged: 0 });
    }

    let mut found = Found {
        keys: Vec::new(),
        damaged: 0,
    };
    let mut first_problem = None;
    for block in blocks {
        let result = match block.body {
            None => Err(Problem::new("The block has no end line.")
                .hint("Copy the complete block, with its END line.")),
            Some(_) => match keys(text[block.place.clone()].as_bytes(), control)? {
                Err(()) => Err(damaged()),
                Ok(keys) if keys.is_empty() => {
                    Err(Problem::new("The block contains a signature, and no key.")
                        .hint("Import a revocation with `gpg --import`, and export the key."))
                }
                Ok(keys) => Ok(keys),
            },
        };
        match result {
            Ok(keys) => found.keys.extend(keys),
            Err(problem) => {
                found.damaged += 1;
                first_problem.get_or_insert(problem.in_field("source").at(block.place));
            }
        }
    }
    match first_problem {
        Some(problem) if found.keys.is_empty() => Err(problem),
        _ => Ok(found),
    }
}

/// Returns the keys of a block or of a binary file. `Err(())` means that a key is damaged.
fn keys(bytes: &[u8], control: &Control) -> Result<Result<Vec<PublicOrSecret>, ()>, Problem> {
    let Ok((parser, _)) = PublicOrSecret::from_reader_many(bytes) else {
        return Ok(Err(()));
    };
    let mut keys = Vec::new();
    for key in parser {
        control.check()?;
        let Ok(key) = key else {
            return Ok(Err(()));
        };
        keys.push(key);
    }
    Ok(Ok(keys))
}

fn is_keybox(bytes: &[u8]) -> bool {
    bytes.starts_with(KEYBOX_MARK)
}

fn no_key(bytes: &[u8]) -> Problem {
    let hint = if bytes.get(KEYBOX_MARK_PLACE..).is_some_and(is_keybox) {
        "The file is a database of GnuPG. Export a key with `gpg --armor --export <address>`."
    } else {
        "Paste a block that starts with -----BEGIN PGP PUBLIC KEY BLOCK-----."
    };
    Problem::new("The source contains no OpenPGP key.")
        .hint(hint)
        .in_field("source")
}

fn damaged() -> Problem {
    Problem::new("The OpenPGP key is damaged.").hint("Export or copy the key again.")
}

fn contains(private: Option<Private>) -> &'static str {
    match private {
        None => "Public key",
        Some(private) if private.has_primary => "Private key",
        Some(_) => "Private key of the subkeys",
    }
}

fn one(key: &Key, clock: &Clock) -> Report {
    let mut report = Report::new();
    let primary = &key.primary;
    let state = primary.state(clock.second());
    if let Some(reason) = &key.revocation {
        let reason = if reason.is_empty() {
            "No reason exists.".to_owned()
        } else {
            format!("Reason: {reason}.")
        };
        report = report.note(Tone::Caution, format!("The key is revoked. {reason}"));
    }
    if key.has_other_revocation {
        report = report.note(
            Tone::Caution,
            "The key contains a revocation, and Kogu cannot verify its signature.",
        );
    }
    if let (State::Expired, Some(end)) = (state, primary.expires) {
        let text = format!("The key expired {}.", clock.distance(end));
        report = report.note(Tone::Caution, text);
    }
    report = notes_about_parts(report, std::slice::from_ref(key));

    let user = key.users.first().map_or("None", |user| user.text.as_str());
    let mut facts = vec![
        Fact::new("User ID", user),
        Fact::new("Contains", contains(key.private)),
    ];
    facts.extend(key.private.map(encryption));
    facts.push(
        Fact::new("Created", date_time(clock, primary.created))
            .note(clock.distance(primary.created)),
    );
    facts.push(match primary.expires {
        None => Fact::new("Expires", "Never"),
        Some(end) => {
            let fact = Fact::new("Expires", date_time(clock, end)).note(clock.distance(end));
            match state {
                State::Expired => fact.tone(Tone::Caution),
                _ => fact,
            }
        }
    });
    facts.push(Fact::new("Fingerprint", &primary.fingerprint));
    facts.push(Fact::new("Key ID", &primary.id));
    report = report.facts("Key", facts);
    if key.users.len() > 1 {
        report = report.with(users(key, clock));
    }
    report.with(Table {
        title: "Key and subkeys".to_owned(),
        columns: part_columns(is_mixed(key)),
        rows: rows(std::slice::from_ref(key), clock, false),
    })
}

/// Returns the fact about the passphrase of a private key.
pub fn encryption(private: Private) -> Fact {
    let fact = |value| Fact::new("Encryption", value);
    match private.protection {
        Some(protection) => {
            let fact = fact(protection.name());
            match protection {
                Protection::Open => fact.note("whoever has the file can use the key"),
                Protection::Passphrase | Protection::Missing => fact,
            }
        }
        None => fact("Only a part").tone(Tone::Caution),
    }
}

/// Tells if a passphrase protects only some private parts of the key.
fn is_mixed(key: &Key) -> bool {
    key.private
        .is_some_and(|private| private.protection.is_none())
}

fn users(key: &Key, clock: &Clock) -> Table {
    let rows = key.users.iter().take(ROW_LIMIT).enumerate();
    let rows = rows.map(|(index, user)| {
        let state = if user.is_revoked {
            Cell::from("Revoked").tone(Tone::Caution)
        } else if !user.is_verified {
            Cell::from("Unverified").tone(Tone::Caution)
        } else if index == 0 {
            Cell::from("Primary")
        } else {
            Cell::default()
        };
        let created = user.created.map(|created| date(clock, created));
        vec![
            Cell::from(user.text.as_str()),
            created.unwrap_or_default(),
            state,
        ]
    });
    Table {
        title: "User IDs".to_owned(),
        columns: ["User ID", "Created", "State"].map(Column::new).into(),
        rows: rows.collect(),
    }
}

fn several(keys: &[Key], clock: &Clock) -> Report {
    let mut report = Report::new();
    for (state, name) in [(State::Revoked, "revoked"), (State::Expired, "expired")] {
        let keys = keys.iter();
        let count = keys
            .filter(|key| key.primary.state(clock.second()) == state)
            .count();
        if count > 0 {
            let verb = if count == 1 { "is" } else { "are" };
            let text = format!("{} {verb} {name}.", format::count(count, "key"));
            report = report.note(Tone::Caution, text);
        }
    }
    report = notes_about_parts(report, keys);
    let count: usize = keys.iter().map(|key| key.parts().count()).sum();
    if count > ROW_LIMIT {
        let limit = format::number(ROW_LIMIT as u64);
        let text = format!("The table contains the first {limit} keys and subkeys.");
        report = report.note(Tone::Caution, text);
    }
    let mut columns = vec![Column::new("User ID")];
    columns.extend(part_columns(keys.iter().any(is_mixed)));
    report.with(Table {
        title: format::count(keys.len(), "key"),
        columns,
        rows: rows(keys, clock, true),
    })
}

/// Adds a note about parts without a passphrase, about weak keys, and about parts without a
/// valid signature.
fn notes_about_parts(mut report: Report, keys: &[Key]) -> Report {
    let mut mixed = keys.iter().filter(|key| is_mixed(key));
    if let Some(key) = mixed.next() {
        let is_open = key.primary.protection == Some(Protection::Open);
        report = report.note(
            Tone::Caution,
            if is_open {
                "The primary key has no passphrase, although another part has one. Whoever has \
                 the file can use the primary key."
            } else {
                "A subkey has no passphrase, although another part has one. Whoever has the file \
                 can use the subkey."
            },
        );
    }
    let parts = || keys.iter().flat_map(Key::parts);
    if let Some(part) = parts().find(|part| part.is_weak && !part.is_revoked) {
        report = report.note(
            Tone::Caution,
            format!(
                "{} is not safe. Create a key with RSA 3072 or with Ed25519.",
                part.algorithm
            ),
        );
    }
    let mut users = keys.iter().filter_map(|key| key.users.first());
    if parts().any(|part| !part.is_verified) || users.any(|user| !user.is_verified) {
        report = report.note(
            Tone::Caution,
            "Kogu cannot verify the signature of a part. Do not trust the user ID, the use, \
             and the end of the key.",
        );
    }
    if parts().any(|part| part.is_verified && !part.is_confirmed) {
        report = report.note(
            Tone::Caution,
            "A subkey for signatures does not confirm that it belongs to the key. Do not trust \
             its signatures.",
        );
    }
    report
}

/// Returns the columns for a part. Only a key with different parts needs the column with the
/// encryption.
fn part_columns(has_encryption: bool) -> Vec<Column> {
    let mut columns: Vec<_> = ["Part", "Algorithm", "Use", "Created", "Expires", "State"]
        .map(Column::new)
        .into();
    if has_encryption {
        columns.push(Column::new("Encryption"));
    }
    columns.push(Column::code("Fingerprint"));
    columns
}

/// Returns a row for each key and each subkey.
fn rows(keys: &[Key], clock: &Clock, has_users: bool) -> Vec<Vec<Cell>> {
    let has_encryption = keys.iter().any(is_mixed);
    let now = clock.second();
    let parts = keys.iter().flat_map(|key| {
        key.states(now)
            .enumerate()
            .map(move |(index, part)| (key, index, part))
    });
    let rows = parts.take(ROW_LIMIT).map(|(key, index, (part, state))| {
        let name = match (has_users, key.private.is_some(), index) {
            (false, _, 0) => "Key",
            (false, _, _) => "Subkey",
            (true, false, 0) => "Public key",
            (true, false, _) => "Public subkey",
            (true, true, 0) => "Private key",
            (true, true, _) => "Private subkey",
        };
        let user = key.users.first().map_or("", |user| user.text.as_str());
        let mut row = Vec::new();
        if has_users {
            row.push(Cell::from(user));
        }
        row.push(Cell::from(name));
        row.extend(part_cells(part, state, clock));
        if has_encryption {
            row.push(encryption_cell(part));
        }
        row.push(Cell::from(part.fingerprint.as_str()));
        row
    });
    rows.collect()
}

fn encryption_cell(part: &Part) -> Cell {
    let Some(protection) = part.protection else {
        return Cell::default();
    };
    let cell = Cell::from(protection.name());
    match protection {
        Protection::Open => cell.tone(Tone::Caution),
        Protection::Passphrase | Protection::Missing => cell,
    }
}

fn part_cells(part: &Part, state: State, clock: &Clock) -> [Cell; 5] {
    let tone = match state {
        State::Valid => Tone::Plain,
        State::Expired
        | State::Revoked
        | State::Unverified
        | State::PrimaryExpired
        | State::PrimaryRevoked => Tone::Caution,
    };
    let weakness = if part.is_weak {
        Tone::Caution
    } else {
        Tone::Plain
    };
    [
        Cell::from(part.algorithm.as_str()).tone(weakness),
        Cell::from(part.uses.as_str()),
        date(clock, part.created),
        match part.expires {
            Some(end) => date(clock, end),
            None => Cell::ordered("Never", f64::INFINITY),
        },
        Cell::from(state.name()).tone(tone),
    ]
}

fn date(clock: &Clock, second: i64) -> Cell {
    // A time in OpenPGP has 32 bits, so a date always exists.
    Cell::ordered(clock.date(second).unwrap_or_default(), second as f64)
}

/// Returns a time with its time zone.
pub fn date_time(clock: &Clock, second: i64) -> String {
    clock.date_time(second).unwrap_or_default()
}
