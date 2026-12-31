//! Creates a password hash.

use std::time::Instant;

use kogu_tool::{Control, Fact, Input, Language, Problem, Report, Text, Tone, format};

use super::{
    long_password,
    settings::{Pbkdf2Hash, Settings},
    stored,
};
use crate::random;

pub fn create(input: &Input, control: &Control) -> Result<Report, Problem> {
    control.check()?;
    let password = input.text("source").as_bytes();
    let settings = settings(input);
    let mut salt = [0; 16];
    random::fill(&mut salt)?;
    let start = Instant::now();
    let hash = stored::create(&settings, password, salt, control)?;
    let time = start.elapsed();

    let title = format!("{} hash", settings.name());
    let mut report = Report::new().with(Text::new(title, hash, Language::Plain, "password-hash"));
    let warnings = [settings.weakness(), long_password(&settings, password)];
    for text in warnings.into_iter().flatten() {
        report = report.note(Tone::Caution, text);
    }
    let mut facts = settings.facts();
    facts.push(
        Fact::new("Calculation time", format::duration(time))
            .note("An attacker needs the same work for each guess."),
    );
    Ok(report.facts("Settings", facts))
}

/// Returns the settings from the form.
pub fn settings(input: &Input) -> Settings {
    // The form limits each number, so the conversion never fails.
    let number = |id| u32::try_from(input.number(id)).unwrap_or_default();
    match input.choice("algorithm") {
        "bcrypt" => Settings::Bcrypt {
            version: "2b".to_owned(),
            cost: number("cost"),
        },
        "scrypt" => Settings::Scrypt {
            log_n: number("scrypt_cost"),
            r: 8,
            p: 1,
        },
        "pbkdf2" => Settings::Pbkdf2 {
            hash: Pbkdf2Hash::Sha256,
            iterations: number("iterations"),
        },
        _ => Settings::Argon2 {
            algorithm: argon2::Algorithm::Argon2id,
            version: argon2::Version::V0x13,
            memory: number("memory").saturating_mul(1024),
            passes: number("passes"),
            lanes: number("lanes"),
        },
    }
}
