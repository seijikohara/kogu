//! The tool that creates and uses RSA keys.

mod create;
mod crypt;
mod form;
mod key;
mod signature;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use kogu_tool::{
    Choice, Clip, Confidence, Control, Field, Group, Info, Input, Language, Problem, Recognition,
    Report, Tool, Trigger,
};

use key::{KEY, Key, PASSPHRASE};

pub use key::{public_key, short_key};

use crate::pem;

static INFO: Info = Info {
    id: "rsa",
    name: "RSA",
    summary: "Create RSA keys, encrypt, decrypt, sign, and verify",
    group: Group::Security,
    keywords: &["pem", "pkcs", "oaep", "pss", "public key", "signature"],
    icon: "key-square",
    contacts: None,
};

const CREATE: &str = "create";
const ENCRYPT: &str = "encrypt";
const DECRYPT: &str = "decrypt";
const SIGN: &str = "sign";
const VERIFY: &str = "verify";
const MODES: &[Choice] = &[
    Choice::new(CREATE, "Create"),
    Choice::new(ENCRYPT, "Encrypt"),
    Choice::new(DECRYPT, "Decrypt"),
    Choice::new(SIGN, "Sign"),
    Choice::new(VERIFY, "Verify"),
];

const EXAMPLE_TEXT: &str = "Kogu 日本語";
/// A key for examples. `/usr/bin/openssl genrsa` created the key only for Kogu.
const EXAMPLE_PRIVATE_KEY: &str = include_str!("../../fixtures/rsa/private-pkcs8.pem");
/// The public part of `EXAMPLE_PRIVATE_KEY`.
const EXAMPLE_PUBLIC_KEY: &str = include_str!("../../fixtures/rsa/public.pem");
/// The encrypted `EXAMPLE_TEXT` from `/usr/bin/openssl pkeyutl`.
const EXAMPLE_CIPHERTEXT: &str = include_str!("../../fixtures/rsa/ciphertext-oaep-sha256.txt");
/// The signature of `EXAMPLE_TEXT` from `/usr/bin/openssl dgst`.
const EXAMPLE_SIGNATURE: &str = include_str!("../../fixtures/rsa/signature-pkcs1-sha256.txt");

/// The part of a long text that the start page examines, in bytes.
const START: usize = 65_536;

/// Creates and uses RSA keys.
#[derive(Debug)]
pub struct Rsa;

impl Tool for Rsa {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn modes(&self) -> &'static [Choice] {
        MODES
    }

    fn fields(&self, input: &Input) -> Vec<Field> {
        let private_key = Field::text(KEY, "Private key", Language::Pem)
            .hint("Paste a PEM text with a private key");
        let public_key = Field::text(KEY, "Public key", Language::Pem)
            .hint("Paste a PEM text with a public key")
            .help("A private key also contains the public key.");
        let passphrase = Field::secret(PASSPHRASE, "Passphrase of the key")
            .hint("Only for an encrypted key")
            .optional();
        let padding = Field::choice("padding", "Padding", crypt::PADDINGS);
        let form = Field::choice(form::FORM, "Form", form::FORMS);
        let scheme = Field::choice("scheme", "Scheme", signature::SCHEMES);
        let hash = Field::choice("hash", "Hash", signature::HASHES);
        match input.mode() {
            ENCRYPT => vec![
                padding,
                form,
                Field::content("source", "Text", Language::Plain).hint("Type a short text"),
                public_key,
                passphrase,
            ],
            DECRYPT => vec![
                padding,
                form,
                Field::content("source", "Ciphertext", Language::Plain).hint("Paste a ciphertext"),
                private_key,
                passphrase,
            ],
            SIGN => vec![
                scheme,
                hash,
                form,
                Field::content("source", "Text", Language::Plain)
                    .hint("Type a text, or choose a file"),
                private_key,
                passphrase,
            ],
            VERIFY => vec![
                scheme,
                hash,
                Field::content("source", "Text", Language::Plain)
                    .hint("Paste the signed text, or choose the signed file"),
                Field::text("signature", "Signature", Language::Plain)
                    .hint("Paste a signature as Base64 or hexadecimal"),
                public_key,
                passphrase,
            ],
            _ => {
                let mut fields = vec![
                    Field::choice("bits", "Length", create::LENGTHS).preselect("3072"),
                    Field::choice("form", "Form", create::FORMS),
                ];
                // PKCS #1 has no standard for an encrypted key.
                if input.choice("form") != create::PKCS1 {
                    fields.push(
                        Field::secret(PASSPHRASE, "Passphrase")
                            .hint("Leave the field empty for a key without encryption")
                            .optional(),
                    );
                }
                fields
            }
        }
    }

    fn trigger(&self, input: &Input) -> Trigger {
        match input.mode() {
            CREATE => Trigger::Request { label: "Create" },
            _ => Trigger::Live,
        }
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        match input.mode() {
            ENCRYPT => crypt::encrypt(input, control),
            DECRYPT => crypt::decrypt(input, control),
            SIGN => signature::sign(input, control),
            VERIFY => signature::verify(input, control),
            _ => create::create(input, control),
        }
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Text(text) = clip else {
            return None;
        };
        if !text.starts_with("-----BEGIN ") || text.len() > START {
            return None;
        }
        let blocks = pem::blocks(text);
        let [block] = blocks.as_slice() else {
            return None;
        };
        if block.label == "ENCRYPTED PRIVATE KEY" {
            // Only the passphrase shows the type of the key.
            let input = Input::new(SIGN).with(KEY, text);
            let description = "Encrypted private key";
            return Some(Recognition::new(Confidence::Likely, description, input));
        }
        let key = key::read(text, "", &Control::default()).ok()?;
        let bits = key::bits(key.public());
        let (mode, description) = match key {
            Key::Private(_) => (SIGN, format!("RSA private key with {bits} bits")),
            Key::Public(_) => (ENCRYPT, format!("RSA public key with {bits} bits")),
        };
        let input = Input::new(mode).with(KEY, text);
        Some(Recognition::new(Confidence::Certain, description, input))
    }

    fn receive(&self, text: &Arc<str>) -> Option<Input> {
        Some(Input::new(ENCRYPT).with("source", text))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        let input = Input::new(mode);
        Some(match mode {
            ENCRYPT => input
                .with("source", EXAMPLE_TEXT)
                .with(KEY, EXAMPLE_PUBLIC_KEY),
            DECRYPT => input
                .with("source", EXAMPLE_CIPHERTEXT.trim())
                .with(KEY, EXAMPLE_PRIVATE_KEY),
            SIGN => input
                .with("source", EXAMPLE_TEXT)
                .with(KEY, EXAMPLE_PRIVATE_KEY),
            VERIFY => input
                .with("source", EXAMPLE_TEXT)
                .with("signature", EXAMPLE_SIGNATURE.trim())
                .with(KEY, EXAMPLE_PUBLIC_KEY),
            _ => input,
        })
    }
}
