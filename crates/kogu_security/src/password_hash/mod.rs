//! The tool that creates and checks password hashes.

mod create;
mod pbkdf2;
mod settings;
mod stored;
#[cfg(test)]
mod tests;

use std::{sync::Arc, time::Instant};

use kogu_tool::{
    Choice, Clip, Confidence, Control, Fact, Field, Group, Info, Input, Language, Problem,
    Recognition, Report, Tone, Tool, Trigger, format,
};

use settings::{BCRYPT_BYTES, Settings};
use stored::Stored;

static INFO: Info = Info {
    id: "password-hash",
    name: "Password Hash",
    summary: "Create and check bcrypt, Argon2, scrypt, and PBKDF2 hashes",
    group: Group::Security,
    keywords: &[
        "bcrypt", "argon2", "argon2id", "scrypt", "pbkdf2", "htpasswd", "salt", "kdf",
    ],
    icon: "lock-keyhole",
    contacts: None,
};

const CREATE: &str = "create";
const CHECK: &str = "check";
const MODES: &[Choice] = &[Choice::new(CREATE, "Create"), Choice::new(CHECK, "Check")];

const ALGORITHMS: &[Choice] = &[
    Choice::new("argon2id", "Argon2id"),
    Choice::new("bcrypt", "bcrypt"),
    Choice::new("scrypt", "scrypt"),
    Choice::new("pbkdf2", "PBKDF2-SHA256"),
];

/// The texts before the parts of a hash that the tool knows.
const PREFIXES: &[&str] = &["$2a$", "$2b$", "$2y$", "$argon2", "$scrypt$", "$pbkdf2-"];

const EXAMPLE_PASSWORD: &str = "correct horse battery staple";
/// The hash of `EXAMPLE_PASSWORD` from `/usr/sbin/htpasswd -nbB -C 10`.
const EXAMPLE_HASH: &str = "$2y$10$QrQIqwDTFl4UvPb2eI33j.uH1ffl2MVwbNWUNZnJLmcL52D5n2YR6";

/// Creates and checks password hashes.
#[derive(Debug)]
pub struct PasswordHash;

impl Tool for PasswordHash {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn modes(&self) -> &'static [Choice] {
        MODES
    }

    fn fields(&self, input: &Input) -> Vec<Field> {
        let password = Field::secret("source", "Password").hint("Type a password");
        if input.mode() == CHECK {
            return vec![
                password,
                Field::text("hash", "Hash", Language::Plain)
                    .hint("Paste a hash that starts with $2b$, $argon2, $scrypt$, or $pbkdf2-"),
            ];
        }
        let mut fields = vec![
            password,
            Field::choice("algorithm", "Algorithm", ALGORITHMS),
        ];
        // The defaults are the minimum values of the Password Storage Cheat Sheet of OWASP.
        // Only the cost of bcrypt is higher, as in most libraries.
        match input.choice("algorithm") {
            "bcrypt" => fields.push(
                Field::number("cost", "Cost", 12, 4, 15).help("One step more doubles the time."),
            ),
            "scrypt" => fields.push(
                Field::number("scrypt_cost", "Cost as a power of 2", 17, 10, 20)
                    .help("One step more doubles the time and the memory."),
            ),
            "pbkdf2" => fields.push(Field::number(
                "iterations",
                "Iterations",
                600_000,
                1_000,
                10_000_000,
            )),
            _ => fields.extend([
                Field::number("memory", "Memory in MiB", 19, 1, 1024),
                Field::number("passes", "Passes", 2, 1, 10),
                Field::number("lanes", "Parallelism", 1, 1, 16),
            ]),
        }
        fields
    }

    fn trigger(&self, input: &Input) -> Trigger {
        let is_check = input.mode() == CHECK;
        Trigger::Request {
            label: if is_check { "Check" } else { "Create" },
        }
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        if input.mode() == CHECK {
            check(input, control).map_err(|problem| problem.in_field("hash"))
        } else {
            create::create(input, control)
        }
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Text(text) = clip else {
            return None;
        };
        let text = text.trim();
        let is_hash = PREFIXES.iter().any(|prefix| text.starts_with(prefix));
        if !is_hash || text.contains(char::is_whitespace) {
            return None;
        }
        let description = match Stored::read(text) {
            Ok(stored) => describe(&stored.settings),
            Err(_) => "Damaged password hash".to_owned(),
        };
        let input = Input::new(CHECK).with("hash", text);
        Some(Recognition::new(Confidence::Certain, description, input))
    }

    fn receive(&self, text: &Arc<str>) -> Option<Input> {
        let stored = Stored::read(text).ok();
        stored.map(|_| Input::new(CHECK).with("hash", text.trim()))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        let input = Input::new(mode).with("source", EXAMPLE_PASSWORD);
        Some(if mode == CHECK {
            input.with("hash", EXAMPLE_HASH)
        } else {
            input
        })
    }
}

fn describe(settings: &Settings) -> String {
    let name = settings.name();
    match settings {
        Settings::Bcrypt { cost, .. } => format!("{name} password hash with cost {cost}"),
        Settings::Pbkdf2 { iterations, .. } => {
            let iterations = format::number(u64::from(*iterations));
            format!("{name} password hash with {iterations} iterations")
        }
        _ => format!("{name} password hash"),
    }
}

fn check(input: &Input, control: &Control) -> Result<Report, Problem> {
    control.check()?;
    let password = input.text("source").as_bytes();
    let stored = Stored::read(input.text("hash"))?;
    let start = Instant::now();
    let is_correct = stored.verify(password, control)?;
    let time = start.elapsed();

    let mut report = if is_correct {
        Report::new().note(Tone::Good, "The password is correct.")
    } else {
        Report::new().note(Tone::Bad, "The password is wrong.")
    };
    let settings = &stored.settings;
    let warnings = [settings.weakness(), long_password(settings, password)];
    for text in warnings.into_iter().flatten() {
        report = report.note(Tone::Caution, text);
    }
    let mut facts = settings.facts();
    facts.push(Fact::new("Salt", format::count(stored.salt.len(), "byte")));
    facts.push(Fact::new("Calculation time", format::duration(time)));
    Ok(report.facts("Settings", facts))
}

/// Returns the warning for a password that bcrypt does not use completely.
fn long_password(settings: &Settings, password: &[u8]) -> Option<String> {
    let is_long = matches!(settings, Settings::Bcrypt { .. }) && password.len() > BCRYPT_BYTES;
    is_long.then(|| {
        format!(
            "The password has {} bytes. bcrypt uses only the first {BCRYPT_BYTES} bytes.",
            format::number(password.len() as u64)
        )
    })
}
