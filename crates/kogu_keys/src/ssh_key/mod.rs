//! The tool that creates and reads SSH keys.

mod create;
mod entry;
mod read;
mod recognize;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use kogu_tool::{
    Choice, Clip, Control, Field, Group, Info, Input, Language, Problem, Recognition, Report, Tool,
    Trigger,
};

static INFO: Info = Info {
    id: "ssh-key",
    name: "SSH Key",
    summary: "Create and read SSH keys",
    group: Group::Security,
    keywords: &[
        "ssh",
        "ed25519",
        "ecdsa",
        "openssh",
        "fingerprint",
        "authorized_keys",
        "known_hosts",
        "ssh-keygen",
    ],
    icon: "square-terminal",
    contacts: None,
};

const CREATE: &str = "create";
const READ: &str = "read";
const MODES: &[Choice] = &[Choice::new(CREATE, "Create"), Choice::new(READ, "Read")];

/// The field with the passphrase of the key.
const PASSPHRASE: &str = "passphrase";

/// Keys for examples. `/usr/bin/ssh-keygen` created the keys only for Kogu.
const EXAMPLE_KEYS: &str = include_str!("../../fixtures/ssh/example_authorized_keys");

/// Creates and reads SSH keys.
#[derive(Debug)]
pub struct SshKey;

impl Tool for SshKey {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn modes(&self) -> &'static [Choice] {
        MODES
    }

    fn fields(&self, input: &Input) -> Vec<Field> {
        if input.mode() == READ {
            return vec![
                Field::content("source", "Keys", Language::Plain)
                    .hint("Paste a key, or choose a file such as authorized_keys or known_hosts"),
                Field::secret(PASSPHRASE, "Passphrase of the key")
                    .hint("Only for an encrypted private key")
                    .optional(),
            ];
        }
        vec![
            Field::choice("kind", "Type", create::KINDS),
            Field::line("comment", "Comment")
                .hint("alice@example.com")
                .help("The comment is readable in the public key.")
                .optional(),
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
        let input = Input::new(READ).with("source", text);
        recognize::describe(text).map(|_| input)
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        let input = Input::new(mode);
        Some(match mode {
            READ => input.with("source", EXAMPLE_KEYS),
            _ => input.with("comment", "alice@example.com"),
        })
    }
}
