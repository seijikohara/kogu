//! Reads and writes the text form of a password hash.
//!
//! Argon2, scrypt, and PBKDF2 use the PHC string format:
//! <https://github.com/P-H-C/phc-string-format/blob/master/phc-sf-spec.md>

use std::{fmt, str::FromStr as _};

use data_encoding::BASE64_NOPAD;
use kogu_tool::{Control, Problem};

use super::settings::{Pbkdf2Hash, Settings, not_valid};
use crate::bytes;

/// The longest hash, in bytes. PBKDF2 repeats its work for each 32 or 64 bytes.
const HASH_LIMIT: usize = 512;
/// The length of each bcrypt hash, in characters.
const BCRYPT_LENGTH: usize = 60;
/// The characters of an unknown algorithm in a sentence.
const NAME_SHOWN: usize = 20;

/// A password hash.
pub struct Stored {
    pub settings: Settings,
    pub salt: Vec<u8>,
    hash: Vec<u8>,
    /// The complete text.
    text: String,
}

/// An attacker can guess the password with the hash, so the output contains only the
/// settings.
impl fmt::Debug for Stored {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Stored")
            .field("settings", &self.settings)
            .finish_non_exhaustive()
    }
}

impl Stored {
    /// Reads a hash.
    ///
    /// # Errors
    ///
    /// Returns a problem if the text is not a password hash, if its algorithm is unknown,
    /// or if a part is missing.
    pub fn read(text: &str) -> Result<Self, Problem> {
        let text = text.trim();
        let Some(rest) = text.strip_prefix('$') else {
            return Err(Problem::new("The text is not a password hash.")
                .hint("Paste a text that starts with $2b$, $argon2, $scrypt$, or $pbkdf2-."));
        };
        let parts: Vec<_> = rest.split('$').collect();
        let (settings, salt, hash) = match parts.as_slice() {
            ["2a" | "2b" | "2x" | "2y", ..] => return Self::read_bcrypt(text),
            ["argon2d" | "argon2i" | "argon2id", rest @ ..] => read_argon2(parts[0], rest)?,
            ["scrypt", settings, salt, hash] => {
                let settings = Settings::Scrypt {
                    log_n: parameter(settings, "ln")?,
                    r: parameter(settings, "r")?,
                    p: parameter(settings, "p")?,
                };
                (settings, *salt, *hash)
            }
            [
                name @ ("pbkdf2-sha256" | "pbkdf2-sha512"),
                settings,
                salt,
                hash,
            ] => {
                // Passlib writes only the number.
                let iterations = settings.parse();
                let settings = Settings::Pbkdf2 {
                    hash: if *name == "pbkdf2-sha256" {
                        Pbkdf2Hash::Sha256
                    } else {
                        Pbkdf2Hash::Sha512
                    },
                    iterations: iterations.or_else(|_| parameter(settings, "i"))?,
                };
                (settings, *salt, *hash)
            }
            ["scrypt" | "pbkdf2-sha256" | "pbkdf2-sha512", ..] => return Err(damaged()),
            _ => {
                let name: String = parts[0].chars().take(NAME_SHOWN).collect();
                let text = format!("The tool does not know the algorithm {name}.");
                return Err(Problem::new(text)
                    .hint("The tool knows bcrypt, Argon2, scrypt, and PBKDF2 with SHA-2."));
            }
        };
        let decode = |part: &str| bytes::from_base64(&part.replace('.', "+"));
        let salt = decode(salt).ok_or_else(damaged)?;
        let hash = decode(hash).ok_or_else(damaged)?;
        if hash.is_empty() || hash.len() > HASH_LIMIT {
            return Err(damaged());
        }
        Ok(Self {
            settings,
            salt,
            hash,
            text: text.to_owned(),
        })
    }

    fn read_bcrypt(text: &str) -> Result<Self, Problem> {
        let length = text.chars().count();
        if length != BCRYPT_LENGTH {
            let text =
                format!("A bcrypt hash has {BCRYPT_LENGTH} characters, but the text has {length}.");
            return Err(Problem::new(text).hint("Copy the complete hash again."));
        }
        let parts = bcrypt::HashParts::from_str(text).map_err(|_| damaged())?;
        let cost = parts.get_cost();
        if cost < 4 {
            return Err(not_valid());
        }
        Ok(Self {
            settings: Settings::Bcrypt {
                version: text.chars().skip(1).take(2).collect(),
                cost,
            },
            salt: parts.get_salt_raw().to_vec(),
            hash: Vec::new(),
            text: text.to_owned(),
        })
    }

    /// Returns whether the password belongs to the hash.
    ///
    /// # Errors
    ///
    /// Returns a problem if the settings are not valid, if the calculation needs too long,
    /// or if the user cancels the tool.
    pub fn verify(&self, password: &[u8], control: &Control) -> Result<bool, Problem> {
        let length = self.hash.len();
        self.settings.check_size(length)?;
        if matches!(self.settings, Settings::Bcrypt { .. }) {
            return bcrypt::verify(password, &self.text).map_err(|_| not_valid());
        }
        let settings = &self.settings;
        let hash = settings.calculate(password, &self.salt, length, control)?;
        Ok(hash == self.hash)
    }
}

/// Returns the settings, the salt, and the hash.
fn read_argon2<'a>(name: &str, parts: &[&'a str]) -> Result<(Settings, &'a str, &'a str), Problem> {
    let algorithm = argon2::Algorithm::from_str(name).map_err(|_| damaged())?;
    // The first version of Argon2 did not write its number.
    let (version, parts) = match parts {
        [version, rest @ ..] if version.starts_with("v=") => (parameter(version, "v")?, rest),
        _ => (0x10, parts),
    };
    let version = argon2::Version::try_from(version).map_err(|_| {
        Problem::new(format!(
            "The tool does not know version {version} of Argon2."
        ))
        .hint("The tool knows version 16 and version 19.")
    })?;
    let [settings, salt, hash] = parts else {
        return Err(damaged());
    };
    let settings = Settings::Argon2 {
        algorithm,
        version,
        memory: parameter(settings, "m")?,
        passes: parameter(settings, "t")?,
        lanes: parameter(settings, "p")?,
    };
    Ok((settings, salt, hash))
}

/// Reads one number from a list such as `m=19456,t=2,p=1`.
fn parameter(list: &str, name: &str) -> Result<u32, Problem> {
    let values = list.split(',').filter_map(|pair| pair.split_once('='));
    let value = values.into_iter().find(|(key, _)| *key == name);
    let number = value.and_then(|(_, value)| value.parse().ok());
    number.ok_or_else(|| {
        let text = format!("The parameter {name} of the hash is missing, or it is not a number.");
        Problem::new(text).hint("Copy the complete hash again.")
    })
}

fn damaged() -> Problem {
    Problem::new("The password hash is damaged.").hint("Copy the complete hash again.")
}

/// Calculates a new hash and returns its text.
///
/// # Errors
///
/// Returns a problem if the settings are not valid, or if the user cancels the tool.
pub fn create(
    settings: &Settings,
    password: &[u8],
    salt: [u8; 16],
    control: &Control,
) -> Result<String, Problem> {
    /// The length that the reference implementations use, in bytes.
    const LENGTH: usize = 32;
    settings.check_size(LENGTH)?;
    if let Settings::Bcrypt { cost, .. } = settings {
        let hash = bcrypt::hash_with_salt(password, *cost, salt).map_err(|_| not_valid())?;
        return Ok(hash.format_for_version(bcrypt::Version::TwoB));
    }
    let hash = settings.calculate(password, &salt, LENGTH, control)?;
    let hash = BASE64_NOPAD.encode(&hash);
    let salt = BASE64_NOPAD.encode(&salt);
    let start = match settings {
        Settings::Argon2 {
            algorithm,
            version,
            memory,
            passes,
            lanes,
        } => format!(
            "{algorithm}$v={}$m={memory},t={passes},p={lanes}",
            u32::from(*version)
        ),
        Settings::Scrypt { log_n, r, p } => format!("scrypt$ln={log_n},r={r},p={p}"),
        Settings::Pbkdf2 { hash, iterations } => {
            let hash = match hash {
                Pbkdf2Hash::Sha256 => "sha256",
                Pbkdf2Hash::Sha512 => "sha512",
            };
            format!("pbkdf2-{hash}$i={iterations},l={LENGTH}")
        }
        Settings::Bcrypt { .. } => return Err(not_valid()),
    };
    Ok(format!("${start}${salt}${hash}"))
}
