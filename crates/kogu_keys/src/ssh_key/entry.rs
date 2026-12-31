//! Finds the keys in the files of OpenSSH.

use std::ops::Range;

use kogu_tool::{Control, Problem};
use md5::{Digest as _, Md5};
use ssh_key::{
    Algorithm, Certificate, HashAlg, Kdf, PrivateKey, PublicKey,
    known_hosts::HostPatterns,
    public::{KeyData, RsaPublicKey},
};

use super::PASSPHRASE;
use crate::{
    background, bytes,
    pem::{self, Block},
    rsa_tool,
};

/// The start of the Base64 text of each public key. The key starts with the length of its
/// type as a number of 4 bytes, so the first bytes are zero.
const KEY_START: &str = "AAAA";
/// The end of the type of a certificate.
const CERTIFICATE_END: &str = "-cert-v01@openssh.com";
/// The text before a host name that OpenSSH replaced by a hash.
const HASH_START: &str = "|1|";

/// The highest number of rounds of the function for passphrases. The default of
/// `ssh-keygen` is 16, and 1,000 rounds need some seconds.
const ROUND_LIMIT: u32 = 1_000;

/// The names of the options in the file `authorized_keys`, as `sshd(8)` lists them.
const OPTIONS: &[&str] = &[
    "agent-forwarding",
    "cert-authority",
    "command",
    "environment",
    "expiry-time",
    "from",
    "no-agent-forwarding",
    "no-port-forwarding",
    "no-pty",
    "no-touch-required",
    "no-user-rc",
    "no-x11-forwarding",
    "permitlisten",
    "permitopen",
    "port-forwarding",
    "principals",
    "pty",
    "restrict",
    "tunnel",
    "user-rc",
    "verify-required",
    "x11-forwarding",
];

/// The private part of a key.
#[derive(Debug, PartialEq, Eq)]
pub struct Private {
    /// The method of the encryption and its explanation. `None` means that the key has no
    /// encryption.
    pub encryption: Option<(String, String)>,
    /// Whether the tool used the passphrase.
    pub is_unlocked: bool,
}

/// A key with the other values in its line. The value never contains the private key.
#[derive(Debug)]
pub struct Entry {
    /// The number of the line. The first line has the number 1.
    pub line: usize,
    pub key: KeyData,
    /// The comment. `None` means that only the encrypted part contains it.
    pub comment: Option<String>,
    /// `None` for a public key.
    pub private: Option<Private>,
    /// The options in the file `authorized_keys`.
    pub options: String,
    /// The hosts in the file `known_hosts`.
    pub hosts: String,
}

/// All keys of a source.
#[derive(Debug, Default)]
pub struct Entries {
    pub entries: Vec<Entry>,
    /// The number and the place of each line that looks like a key, but is not readable.
    pub damaged: Vec<(usize, Range<usize>)>,
}

impl Entry {
    /// Creates a public key without options and hosts.
    pub fn new(line: usize, key: KeyData, comment: &str) -> Self {
        Self {
            line,
            key,
            comment: Some(comment.to_owned()),
            private: None,
            options: String::new(),
            hosts: String::new(),
        }
    }

    /// Returns the key without the certificate around it.
    fn plain_key(&self) -> &KeyData {
        match &self.key {
            KeyData::Certificate(certificate) => certificate.public_key(),
            key => key,
        }
    }

    /// Returns the type, such as `Ed25519`.
    pub fn kind(&self) -> String {
        let kind = name(&self.plain_key().algorithm());
        match self.key {
            KeyData::Certificate(_) => format!("{kind} certificate"),
            _ => kind,
        }
    }

    /// Returns the length of the key, in bits. `None` means that the type is unknown.
    pub fn bits(&self) -> Option<u32> {
        Some(match self.plain_key() {
            KeyData::Rsa(key) => key.key_size(),
            KeyData::Dsa(key) => bits(key.p().as_bytes()),
            KeyData::Ecdsa(key) => match key.curve() {
                ssh_key::EcdsaCurve::NistP256 => 256,
                ssh_key::EcdsaCurve::NistP384 => 384,
                ssh_key::EcdsaCurve::NistP521 => 521,
            },
            KeyData::Ed25519(_) | KeyData::SkEd25519(_) | KeyData::SkEcdsaSha2NistP256(_) => 256,
            _ => return None,
        })
    }

    /// Returns why the key is not safe.
    pub fn weakness(&self) -> Option<String> {
        match self.plain_key() {
            KeyData::Dsa(_) => Some(
                "The key uses DSA with a hash of 160 bits. OpenSSH does not accept the type since \
                 version 10.0."
                    .to_owned(),
            ),
            KeyData::Rsa(key) => rsa_tool::short_key(usize::try_from(key.key_size()).ok()?),
            _ => None,
        }
    }

    /// Returns the SHA-256 fingerprint as `ssh-keygen -l` does.
    pub fn sha256(&self) -> String {
        self.plain_key().fingerprint(HashAlg::Sha256).to_string()
    }

    /// Returns the MD5 fingerprint as `ssh-keygen -l -E md5` does. `None` means that the
    /// library cannot write the key.
    pub fn md5(&self) -> Option<String> {
        let key = PublicKey::from(self.plain_key().clone());
        let hash = Md5::digest(key.to_bytes().ok()?);
        let digits = bytes::hex_with_colons(&hash).to_lowercase();
        Some(format!("MD5:{digits}"))
    }
}

/// Returns the name of a type.
fn name(algorithm: &Algorithm) -> String {
    let name = match algorithm {
        Algorithm::Dsa => "DSA",
        Algorithm::Rsa { .. } => "RSA",
        Algorithm::Ed25519 => "Ed25519",
        Algorithm::SkEd25519 => "Ed25519 on a security key",
        Algorithm::SkEcdsaSha2NistP256 => "ECDSA P-256 on a security key",
        Algorithm::Ecdsa { curve } => match curve {
            ssh_key::EcdsaCurve::NistP256 => "ECDSA P-256",
            ssh_key::EcdsaCurve::NistP384 => "ECDSA P-384",
            ssh_key::EcdsaCurve::NistP521 => "ECDSA P-521",
        },
        other => other.as_str(),
    };
    name.to_owned()
}

/// Returns the length of a number without the zeros at its start.
fn bits(number: &[u8]) -> u32 {
    let zeros: u32 = match number.iter().position(|byte| *byte != 0) {
        Some(first) => u32::try_from(first * 8).unwrap_or(0) + number[first].leading_zeros(),
        None => return 0,
    };
    u32::try_from(number.len() * 8).map_or(0, |length| length - zeros)
}

/// Finds all keys in a text.
///
/// # Errors
///
/// Returns a problem if a private key is not readable, or if the user cancels the tool.
pub fn find(text: &str, passphrase: &str, control: &Control) -> Result<Entries, Problem> {
    let blocks = pem::blocks(text);
    if !blocks.is_empty() {
        return in_blocks(text, &blocks, passphrase, control);
    }
    let mut found = Entries::default();
    let mut position = 0;
    for (index, line) in text.split_inclusive('\n').enumerate() {
        control.check()?;
        let start = position;
        position += line.len();
        let content = line.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
        let start = start + line.len() - content.len();
        let content = content.trim_end();
        if content.starts_with('#') {
            continue;
        }
        match in_line(index + 1, content) {
            Line::Key(entry) => found.entries.push(*entry),
            Line::Damaged => {
                let place = start..start + content.len();
                found.damaged.push((index + 1, place));
            }
            Line::Other => {}
        }
    }
    Ok(found)
}

/// The content of a line.
enum Line {
    Key(Box<Entry>),
    Damaged,
    Other,
}

/// Reads a line of the files `*.pub`, `authorized_keys`, and `known_hosts`. The type of the
/// key is the word before the Base64 text.
fn in_line(number: usize, line: &str) -> Line {
    let mut before = Vec::new();
    let mut rest = line;
    let kind = loop {
        let (field, next) = split_field(rest);
        // A line has a marker and the hosts at most before the type of the key.
        if field.is_empty() || before.len() > 2 {
            return Line::Other;
        }
        rest = next;
        if rest.starts_with(KEY_START) {
            break field;
        }
        before.push(field);
    };
    let (base64, comment) = split_field(rest);
    let text = format!("{kind} {base64}");
    let key = if kind.ends_with(CERTIFICATE_END) {
        Certificate::from_openssh(&text).map(KeyData::from)
    } else {
        PublicKey::from_openssh(&text).map(KeyData::from)
    };
    let Ok(key) = key else {
        return Line::Damaged;
    };
    let mut entry = Entry::new(number, key, comment);
    match before[..] {
        [] => {}
        [options] if is_options(options) => options.clone_into(&mut entry.options),
        [hosts] => entry.hosts = host_names(hosts),
        [marker, hosts, ..] => entry.hosts = format!("{marker} {}", host_names(hosts)),
    }
    Line::Key(Box::new(entry))
}

/// Returns the first field and the rest without the space between them. A field of
/// `authorized_keys` can contain spaces between quotation marks.
fn split_field(text: &str) -> (&str, &str) {
    let mut is_quoted = false;
    let mut is_escaped = false;
    let end = text.find(|character: char| {
        match character {
            '"' if !is_escaped => is_quoted = !is_quoted,
            _ if character.is_whitespace() && !is_quoted => return true,
            _ => {}
        }
        is_escaped = character == '\\' && !is_escaped;
        false
    });
    let (field, rest) = text.split_at(end.unwrap_or(text.len()));
    (field, rest.trim_start())
}

fn is_options(field: &str) -> bool {
    let first = field.split(['=', ',']).next().unwrap_or_default();
    OPTIONS.contains(&first.to_ascii_lowercase().as_str())
}

fn host_names(field: &str) -> String {
    if field.starts_with(HASH_START) && field.parse::<HostPatterns>().is_ok() {
        "Hidden by a hash".to_owned()
    } else {
        field.to_owned()
    }
}

fn in_blocks(
    text: &str,
    blocks: &[Block<'_>],
    passphrase: &str,
    control: &Control,
) -> Result<Entries, Problem> {
    let mut found = Entries::default();
    // The first problem has a meaning only if no other block is readable.
    let mut problem = None;
    let (mut line, mut position) = (1, 0);
    for block in blocks {
        control.check()?;
        // A count from the start of the text would need too long for a text with many blocks.
        line += text[position..block.place.start].matches('\n').count();
        position = block.place.start;
        match in_block(text, block, passphrase, control) {
            Ok(mut entry) => {
                entry.line = line;
                found.entries.push(entry);
            }
            Err(error) if error.is_canceled() || error.field == Some(PASSPHRASE) => {
                return Err(error);
            }
            Err(error) => {
                found.damaged.push((line, block.place.clone()));
                problem.get_or_insert(error.in_field("source").at(block.place.clone()));
            }
        }
    }
    match problem {
        Some(problem) if found.entries.is_empty() => Err(problem),
        _ => Ok(found),
    }
}

fn in_block(
    text: &str,
    block: &Block<'_>,
    passphrase: &str,
    control: &Control,
) -> Result<Entry, Problem> {
    if block.label == "OPENSSH PRIVATE KEY" {
        return open_ssh(block, passphrase, control);
    }
    // Old versions of `ssh-keygen` write RSA keys in the form of openssl.
    let source = &text[block.place.clone()];
    let key = match rsa_tool::public_key(source, passphrase, control) {
        Ok(key) => RsaPublicKey::try_from(&key).ok(),
        Err(problem) if problem.is_canceled() || problem.field == Some(PASSPHRASE) => {
            return Err(problem);
        }
        Err(_) => None,
    };
    let key = key.ok_or_else(|| {
        Problem::new(format!(
            "Kogu cannot read the PEM block {} as an SSH key.",
            block.label
        ))
        .hint("Convert a copy of the key with `ssh-keygen -p -f <copy>` first.")
    })?;
    let mut entry = Entry::new(0, key.into(), "");
    entry.private = block.label.ends_with("PRIVATE KEY").then(|| {
        let is_encrypted = block.label.starts_with("ENCRYPTED");
        Private {
            encryption: is_encrypted.then(|| ("PKCS #8".to_owned(), String::new())),
            is_unlocked: is_encrypted,
        }
    });
    Ok(entry)
}

fn open_ssh(block: &Block<'_>, passphrase: &str, control: &Control) -> Result<Entry, Problem> {
    let key = block
        .body
        .and_then(bytes::from_base64)
        .and_then(|content| PrivateKey::from_bytes(&content).ok())
        .ok_or_else(damaged)?;
    let public = key.public_key().key_data().clone();
    if !key.is_encrypted() {
        let mut entry = Entry::new(0, public, key.comment().as_str_lossy());
        entry.private = Some(Private {
            encryption: None,
            is_unlocked: false,
        });
        return Ok(entry);
    }
    let rounds = match key.kdf() {
        Kdf::Bcrypt { rounds, .. } => *rounds,
        _ => 0,
    };
    let encryption = Some((
        key.cipher().as_str().to_owned(),
        format!("bcrypt, {rounds} rounds"),
    ));
    let is_unlocked = !passphrase.is_empty();
    let comment = if is_unlocked {
        if rounds > ROUND_LIMIT {
            return Err(Problem::new(format!(
                "The passphrase needs {rounds} rounds, but Kogu permits {ROUND_LIMIT}."
            ))
            .hint("Remove the passphrase from the field to see the public part.")
            .in_field(PASSPHRASE));
        }
        let passphrase = passphrase.to_owned();
        let key = background::run(control, move || key.decrypt(passphrase))?.map_err(|_| {
            Problem::new("The passphrase of the key is wrong.")
                .hint("Type the passphrase again.")
                .in_field(PASSPHRASE)
        })?;
        Some(key.comment().as_str_lossy().to_owned())
    } else {
        None
    };
    let mut entry = Entry::new(0, public, "");
    entry.comment = comment;
    entry.private = Some(Private {
        encryption,
        is_unlocked,
    });
    Ok(entry)
}

/// Creates the problem for a key that is not complete.
pub fn damaged() -> Problem {
    Problem::new("The SSH key is damaged.").hint("Copy the complete key again.")
}
