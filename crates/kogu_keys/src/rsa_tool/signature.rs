//! Signs and verifies with RSA keys.

use std::{fs::File, io::Read as _};

use kogu_tool::{Choice, Content, Control, Fact, Input, Language, Problem, Report, Text, Tone};
use rsa::{
    PrivateKey, PublicKey,
    pss::{Signature, VerifyingKey},
    signature::hazmat::PrehashVerifier as _,
    traits::PublicKeyParts as _,
};
use sha2::{Digest, Sha256, Sha384, Sha512};

use super::{
    form::{self, FORM},
    key::{self, KEY, PASSPHRASE},
};

pub const SCHEMES: &[Choice] = &[
    Choice::new("pkcs1", "PKCS #1 v1.5"),
    Choice::new("pss", "PSS"),
];
pub const HASHES: &[Choice] = &[
    Choice::new("sha256", "SHA-256"),
    Choice::new("sha384", "SHA-384"),
    Choice::new("sha512", "SHA-512"),
];

/// The part of a file that the tool reads in one step, in bytes.
const STEP: usize = 1 << 20;

/// Evaluates an expression with the type of a hash function.
macro_rules! with_hash {
    ($hash:expr, $type:ident => $result:expr) => {
        match $hash {
            Hash::Sha256 => {
                type $type = Sha256;
                $result
            }
            Hash::Sha384 => {
                type $type = Sha384;
                $result
            }
            Hash::Sha512 => {
                type $type = Sha512;
                $result
            }
        }
    };
}

/// The hash function of a signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hash {
    Sha256,
    Sha384,
    Sha512,
}

/// The method of a signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scheme {
    pub is_pss: bool,
    pub hash: Hash,
}

impl Scheme {
    fn of(input: &Input) -> Self {
        Self {
            is_pss: input.choice("scheme") == "pss",
            hash: match input.choice("hash") {
                "sha384" => Hash::Sha384,
                "sha512" => Hash::Sha512,
                _ => Hash::Sha256,
            },
        }
    }

    fn name(self) -> &'static str {
        if self.is_pss { "PSS" } else { "PKCS #1 v1.5" }
    }

    fn hash_name(self) -> &'static str {
        match self.hash {
            Hash::Sha256 => "SHA-256",
            Hash::Sha384 => "SHA-384",
            Hash::Sha512 => "SHA-512",
        }
    }

    /// Signs a hash. The salt of PSS has the length of the hash. `None` means that the key
    /// is too short for the method, or that macOS returns no random numbers.
    pub fn sign(self, key: &PrivateKey, hash: &[u8]) -> Option<Vec<u8>> {
        with_hash!(self.hash, H => if self.is_pss {
            key.pss_sign_prehash::<H>(hash).ok()
        } else {
            key.pkcs1v15_sign_prehash::<H>(hash).ok()
        })
    }

    /// Returns whether a signature belongs to a hash. The salt of PSS can have each length,
    /// because openssl uses the longest one as its default.
    pub fn verifies(self, key: &PublicKey, hash: &[u8], signature: &[u8]) -> bool {
        with_hash!(self.hash, H => if self.is_pss {
            Signature::try_from(signature).is_ok_and(|signature| {
                let key = VerifyingKey::<H>::new_with_auto_salt_len(key.clone());
                key.verify_prehash(hash, &signature).is_ok()
            })
        } else {
            key.pkcs1v15_verify_prehash::<H>(hash, signature).is_ok()
        })
    }
}

/// Signs the source with the key of the form.
///
/// # Errors
///
/// Returns a problem if the key is not a private RSA key, or if the source is not readable.
pub fn sign(input: &Input, control: &Control) -> Result<Report, Problem> {
    let key = key::read(input.text(KEY), input.text(PASSPHRASE), control)?;
    let key = key.into_private("a signature")?;
    let scheme = Scheme::of(input);
    let hash = hash(input.content("source"), scheme.hash, control)?;
    let signature = scheme.sign(&key, &hash).ok_or_else(|| {
        Problem::new("The key cannot create a signature with the hash function.")
            .hint("Select SHA-256, or use a longer key.")
            .in_field(KEY)
    })?;
    let signature = form::write(&signature, input.choice(FORM));
    let mut report = Report::new().with(Text::new(
        "Signature",
        signature,
        Language::Plain,
        "signature",
    ));
    let key = key.as_public_key();
    if let Some(weakness) = key::weakness(key) {
        report = report.note(Tone::Caution, weakness);
    }
    Ok(report.facts("Method", facts(key, scheme)))
}

/// Checks the signature of the form.
///
/// # Errors
///
/// Returns a problem if the key or the signature is not readable.
pub fn verify(input: &Input, control: &Control) -> Result<Report, Problem> {
    let key = key::read(input.text(KEY), input.text(PASSPHRASE), control)?;
    let key = key.public();
    let scheme = Scheme::of(input);
    let signature = form::detect(input.text("signature"), key.size(), "signature")
        .map_err(|problem| problem.in_field("signature"))?;
    let hash = hash(input.content("source"), scheme.hash, control)?;
    let mut report = if scheme.verifies(key, &hash, &signature) {
        Report::new().note(Tone::Good, "The signature is valid.")
    } else {
        Report::new()
            .note(Tone::Bad, "The signature is not valid.")
            .note(
                Tone::Plain,
                "The source, the key, the scheme, or the hash function differs from the signature. \
                 A line break at the end of the source is also a difference.",
            )
    };
    if let Some(weakness) = key::weakness(key) {
        report = report.note(Tone::Caution, weakness);
    }
    Ok(report.facts("Method", facts(key, scheme)))
}

fn facts(key: &PublicKey, scheme: Scheme) -> Vec<Fact> {
    vec![
        Fact::new("Key", format!("RSA, {} bits", key::bits(key))),
        Fact::new("Scheme", scheme.name()),
        Fact::new("Hash", scheme.hash_name()),
    ]
}

/// Calculates the hash of a text or of a file. The memory does not limit the file.
fn hash(content: Content<'_>, hash: Hash, control: &Control) -> Result<Vec<u8>, Problem> {
    with_hash!(hash, H => {
        let mut hasher = H::new();
        match content {
            Content::Text(text) => hasher.update(text),
            Content::File(path) => {
                let unreadable = |error| Problem::unreadable(path, &error);
                let mut file = File::open(path).map_err(unreadable)?;
                let mut step = vec![0; STEP];
                loop {
                    control.check()?;
                    let length = file.read(&mut step).map_err(unreadable)?;
                    if length == 0 {
                        break;
                    }
                    hasher.update(&step[..length]);
                }
            }
        }
        Ok(hasher.finalize().to_vec())
    })
}
