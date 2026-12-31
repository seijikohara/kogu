//! Encrypts and decrypts with RSA keys.

use kogu_tool::{
    Bytes, Choice, Content, Control, Fact, Input, Language, Problem, Report, Text, Tone, format,
};
use rsa::{Oaep, Pkcs1v15Encrypt, PrivateKey, PublicKey, traits::PublicKeyParts as _};
use sha1::Sha1;
use sha2::Sha256;

use super::{
    form::{self, FORM},
    key::{self, KEY, PASSPHRASE},
};
use crate::random;

pub const PADDINGS: &[Choice] = &[
    Choice::new("oaep-sha256", "OAEP SHA-256"),
    Choice::new("oaep-sha1", "OAEP SHA-1"),
    Choice::new("pkcs1", "PKCS #1 v1.5"),
];

/// The longest text or file, in bytes. The longest ciphertext has 1,024 bytes, and its
/// text can contain spaces.
const SOURCE_LIMIT: u64 = 1_000_000;

/// How RSA extends a short message to the length of the key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Padding {
    OaepSha256,
    OaepSha1,
    Pkcs1,
}

impl Padding {
    fn of(input: &Input) -> Self {
        match input.choice("padding") {
            "oaep-sha1" => Self::OaepSha1,
            "pkcs1" => Self::Pkcs1,
            _ => Self::OaepSha256,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::OaepSha256 => "OAEP SHA-256",
            Self::OaepSha1 => "OAEP SHA-1",
            Self::Pkcs1 => "PKCS #1 v1.5",
        }
    }

    /// Returns the bytes that the padding needs. RFC 8017 defines the numbers in 7.1.1 and
    /// in 7.2.1.
    fn overhead(self) -> usize {
        match self {
            Self::OaepSha256 => 2 * 32 + 2,
            Self::OaepSha1 => 2 * 20 + 2,
            Self::Pkcs1 => 11,
        }
    }

    /// Returns the longest message for a key, in bytes.
    pub fn capacity(self, key: &PublicKey) -> usize {
        key.size().saturating_sub(self.overhead())
    }

    /// Encrypts a message. `None` means that the message is too long.
    ///
    /// # Errors
    ///
    /// Returns a problem if macOS returns no random numbers.
    pub fn encrypt(self, key: &PublicKey, message: &[u8]) -> Result<Option<Vec<u8>>, Problem> {
        let mut generator = random::generator()?;
        let encrypted = match self {
            Self::OaepSha256 => key.encrypt(&mut generator, Oaep::<Sha256>::new(), message),
            Self::OaepSha1 => key.encrypt(&mut generator, Oaep::<Sha1>::new(), message),
            Self::Pkcs1 => key.encrypt(&mut generator, Pkcs1v15Encrypt, message),
        };
        Ok(encrypted.ok())
    }

    /// Decrypts a message. `None` means that the ciphertext does not belong to the key and
    /// to the padding.
    ///
    /// The time of the calculation could reveal information about the key to an attacker
    /// who measures many decryptions (RUSTSEC-2023-0071). The library contains
    /// corrections since version 0.10.0, and a user decrypts only one message at a time.
    ///
    /// # Errors
    ///
    /// Returns a problem if macOS returns no random numbers.
    pub fn decrypt(self, key: &PrivateKey, ciphertext: &[u8]) -> Result<Option<Vec<u8>>, Problem> {
        let mut generator = random::generator()?;
        let decrypted = match self {
            Self::OaepSha256 => {
                key.decrypt_blinded(&mut generator, Oaep::<Sha256>::new(), ciphertext)
            }
            Self::OaepSha1 => key.decrypt_blinded(&mut generator, Oaep::<Sha1>::new(), ciphertext),
            Self::Pkcs1 => key.decrypt_blinded(&mut generator, Pkcs1v15Encrypt, ciphertext),
        };
        Ok(decrypted.ok())
    }
}

/// Encrypts the source with the key of the form.
///
/// # Errors
///
/// Returns a problem if the key is not usable, or if the source is too long for the key.
pub fn encrypt(input: &Input, control: &Control) -> Result<Report, Problem> {
    let key = key::read(input.text(KEY), input.text(PASSPHRASE), control)?;
    let key = key.public();
    let padding = Padding::of(input);
    let message = input.content("source").bytes(SOURCE_LIMIT)?;
    let capacity = padding.capacity(key);
    let too_long = || {
        Problem::new(format!(
            "The source has {}, but the key and the padding permit at most {}.",
            format::count(message.len(), "byte"),
            format::count(capacity, "byte")
        ))
        .hint("Encrypt long data with AES, and only the AES key with RSA.")
        .in_field("source")
    };
    if message.len() > capacity {
        return Err(too_long());
    }
    let ciphertext = padding.encrypt(key, &message)?.ok_or_else(too_long)?;

    let ciphertext = form::write(&ciphertext, input.choice(FORM));
    let mut report = Report::new().with(Text::new(
        "Ciphertext",
        ciphertext,
        Language::Plain,
        "ciphertext",
    ));
    if let Some(weakness) = key::weakness(key) {
        report = report.note(Tone::Caution, weakness);
    }
    let length = format::count(message.len(), "byte");
    Ok(report.facts(
        "Encryption",
        vec![
            Fact::new("Key", format!("RSA, {} bits", key::bits(key))),
            Fact::new("Padding", padding.name()),
            Fact::new("Source", length)
                .note(format!("at most {}", format::count(capacity, "byte"))),
        ],
    ))
}

/// Decrypts the source with the key of the form.
///
/// # Errors
///
/// Returns a problem if the key is not usable, or if the ciphertext does not belong to it.
pub fn decrypt(input: &Input, control: &Control) -> Result<Report, Problem> {
    let key = key::read(input.text(KEY), input.text(PASSPHRASE), control)?;
    let key = key.into_private("a decryption")?;
    let padding = Padding::of(input);
    let source = input.content("source");
    let bytes = source.bytes(SOURCE_LIMIT)?;
    let ciphertext = match source {
        // Other programs write the bytes of the ciphertext without a text form.
        Content::File(_) if bytes.len() == key.size() => bytes.into_owned(),
        _ => {
            let text = String::from_utf8_lossy(&bytes);
            form::read(&text, input.choice(FORM), key.size(), "ciphertext")
                .map_err(|problem| problem.in_field("source"))?
        }
    };
    let message = padding.decrypt(&key, &ciphertext)?.ok_or_else(|| {
        Problem::new("The ciphertext does not belong to the key and the padding.")
            .hint("Select another padding, or paste another private key.")
            .in_field("source")
    })?;

    let length = format::count(message.len(), "byte");
    let mut report = Report::new();
    report = match String::from_utf8(message) {
        Ok(text) => report.with(Text::new("Text", text, Language::Plain, "decrypted")),
        Err(error) => report
            .note(Tone::Plain, "The decrypted bytes are not UTF-8 text.")
            .with(Bytes {
                title: "Decrypted bytes".to_owned(),
                content: error.into_bytes().into(),
                start: 0,
            }),
    };
    if padding == Padding::Pkcs1 {
        // The library returns invented bytes for a wrong key. A message about the padding
        // would help an attacker.
        report = report.note(
            Tone::Caution,
            "PKCS #1 v1.5 does not reveal a wrong key. The result of a wrong key is random bytes.",
        );
    }
    Ok(report.facts(
        "Decryption",
        vec![
            Fact::new(
                "Key",
                format!("RSA, {} bits", key::bits(key.as_public_key())),
            ),
            Fact::new("Padding", padding.name()),
            Fact::new("Length", length),
        ],
    ))
}
