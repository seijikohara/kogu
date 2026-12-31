//! The tool that creates and reads OpenPGP keys.

mod create;
mod key;
mod read;
mod recognize;
#[cfg(test)]
mod signature_tests;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use kogu_tool::{
    Choice, Clip, Control, Field, Group, Info, Input, Language, Problem, Recognition, Report, Tool,
    Trigger,
};

static INFO: Info = Info {
    id: "gpg-key",
    name: "OpenPGP Key",
    summary: "Create and read OpenPGP keys",
    group: Group::Security,
    keywords: &["gpg", "pgp", "gnupg", "fingerprint", "subkey"],
    icon: "user-key",
    contacts: None,
};

const CREATE: &str = "create";
const READ: &str = "read";
const MODES: &[Choice] = &[Choice::new(CREATE, "Create"), Choice::new(READ, "Read")];

/// The field with the passphrase of a new key.
const PASSPHRASE: &str = "passphrase";

/// A key for examples. Kogu created the key, and nobody uses it.
const EXAMPLE_KEY: &str = include_str!("../../fixtures/open_pgp/example.asc");

/// Creates and reads OpenPGP keys.
#[derive(Debug)]
pub struct OpenPgp;

impl Tool for OpenPgp {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn modes(&self) -> &'static [Choice] {
        MODES
    }

    fn fields(&self, input: &Input) -> Vec<Field> {
        if input.mode() == READ {
            return vec![
                Field::content("source", "Keys", Language::Pem)
                    .hint("Paste a key block, or choose a file from `gpg --export`"),
            ];
        }
        vec![
            Field::line("name", "Name").hint("Alice Example"),
            Field::line("email", "E-mail address")
                .hint("alice@example.com")
                .help("The name and the address are readable in the public key."),
            Field::choice("kind", "Type", create::KINDS),
            Field::choice("expires", "Expires", create::ENDS).preselect(create::DEFAULT_END),
            Field::secret(PASSPHRASE, "Passphrase")
                .hint("Leave the field empty for a key without encryption")
                .optional(),
        ]
    }

    fn trigger(&self, input: &Input) -> Trigger {
        match input.mode() {
            READ => Trigger::Live,
            _ => Trigger::Request { label: "Create" },
        }
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        match input.mode() {
            READ => read::read(input, control),
            _ => create::create(input, control),
        }
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        recognize::recognize(clip)
    }

    fn receive(&self, text: &Arc<str>) -> Option<Input> {
        recognize::describe(text).map(|_| Input::new(READ).with("source", text))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        let input = Input::new(mode);
        Some(match mode {
            READ => input.with("source", EXAMPLE_KEY),
            _ => input
                .with("name", "Alice Example")
                .with("email", "alice@example.com"),
        })
    }
}
