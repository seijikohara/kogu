//! Reads RSA keys.

use std::fmt;

use kogu_tool::{Control, Problem};
use pkcs8::{
    DecodePrivateKey as _, DecodePublicKey as _, EncryptedPrivateKeyInfoRef, ObjectIdentifier,
    PrivateKeyInfoRef, SubjectPublicKeyInfoRef,
    pkcs5::{self, pbes2::Kdf},
};
use rsa::{
    PrivateKey, PublicKey,
    pkcs1::{DecodeRsaPrivateKey as _, DecodeRsaPublicKey as _},
    traits::PublicKeyParts as _,
};

use crate::{
    background, bytes,
    pem::{self, Block},
};

/// The field with the key.
pub const KEY: &str = "key";
/// The field with the passphrase of the key.
pub const PASSPHRASE: &str = "passphrase";

/// The shortest key that current rules accept, in bits. NIST SP 800-131A forbids shorter
/// keys since 2014.
pub const SHORTEST_KEY: usize = 2048;

/// The highest number of iterations of PBKDF2. The calculation needs some seconds.
const ITERATION_LIMIT: u32 = 10_000_000;
/// The highest memory of scrypt, in bytes.
const MEMORY_LIMIT: u64 = 1 << 30;
/// The highest parallelism of scrypt. One step more needs the same time again.
const PARALLELISM_LIMIT: u16 = 16;

/// The identifiers of RSA keys in RFC 8017: `rsaEncryption` and `id-RSASSA-PSS`.
const RSA_METHODS: [ObjectIdentifier; 2] = [
    ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.1"),
    ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.10"),
];
/// The identifiers of other keys that users often paste.
const OTHER_METHODS: [(ObjectIdentifier, &str); 3] = [
    (
        ObjectIdentifier::new_unwrap("1.2.840.10045.2.1"),
        "an elliptic curve key",
    ),
    (
        ObjectIdentifier::new_unwrap("1.3.101.112"),
        "an Ed25519 key",
    ),
    (
        ObjectIdentifier::new_unwrap("1.2.840.10040.4.1"),
        "a DSA key",
    ),
];

/// An RSA key.
pub enum Key {
    Private(Box<PrivateKey>),
    Public(PublicKey),
}

/// The key can be a secret, so the output contains only its type and its length.
impl fmt::Debug for Key {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = match self {
            Self::Private(_) => "Private",
            Self::Public(_) => "Public",
        };
        write!(formatter, "{kind}({} bits)", bits(self.public()))
    }
}

impl Key {
    /// Returns the public part.
    pub fn public(&self) -> &PublicKey {
        match self {
            Self::Private(key) => key.as_public_key(),
            Self::Public(key) => key,
        }
    }

    /// Returns the private part.
    ///
    /// # Errors
    ///
    /// Returns a problem if the key has no private part. `action` names what the tool
    /// does with the key, such as `A signature`.
    pub fn into_private(self, action: &str) -> Result<PrivateKey, Problem> {
        match self {
            Self::Private(key) => Ok(*key),
            Self::Public(_) => Err(Problem::new(format!(
                "The key is a public key, but {action} needs the private key."
            ))
            .hint("Paste the private key.")
            .in_field(KEY)),
        }
    }
}

/// Returns the length of the modulus, in bits.
pub fn bits(key: &PublicKey) -> usize {
    key.n().bit_width_vartime() as usize
}

/// Returns the warning for a key that is too short.
pub fn weakness(key: &PublicKey) -> Option<String> {
    short_key(bits(key))
}

/// Returns the warning for a key with too few bits.
pub fn short_key(bits: usize) -> Option<String> {
    (bits < SHORTEST_KEY).then(|| {
        format!("The RSA key has only {bits} bits. Use a key with at least {SHORTEST_KEY} bits.")
    })
}

/// Reads the public part of the first key of a PEM text.
///
/// # Errors
///
/// Returns a problem if the text contains no RSA key, or if the passphrase is wrong.
pub fn public_key(text: &str, passphrase: &str, control: &Control) -> Result<PublicKey, Problem> {
    read(text, passphrase, control).map(|key| key.public().clone())
}

/// Reads the first key of a PEM text. The passphrase has an effect only on an encrypted
/// key.
///
/// # Errors
///
/// Returns a problem if the text contains no RSA key, or if the passphrase is wrong.
pub fn read(text: &str, passphrase: &str, control: &Control) -> Result<Key, Problem> {
    let blocks = pem::blocks(text);
    let is_key = |block: &&Block<'_>| block.label.ends_with("KEY");
    let Some(block) = blocks.iter().find(is_key).or(blocks.first()) else {
        return Err(no_block(text));
    };
    read_block(block, passphrase, control).map_err(|problem| match problem.field {
        None if !problem.is_canceled() => problem.in_field(KEY).at(block.place.clone()),
        _ => problem,
    })
}

fn no_block(text: &str) -> Problem {
    let problem = if text.trim_start().starts_with("ssh-") {
        Problem::new("The key is an OpenSSH public key, not a PEM text.")
            .hint("Convert the key with `ssh-keygen -e -m PKCS8 -f <file>` first.")
    } else {
        Problem::new("The key is not a PEM text.")
            .hint("Paste the complete key with its BEGIN line and its END line.")
    };
    problem.in_field(KEY)
}

fn read_block(block: &Block<'_>, passphrase: &str, control: &Control) -> Result<Key, Problem> {
    let damaged = || {
        Problem::new("The PEM block of the key is damaged.")
            .hint("Copy the complete block with its BEGIN line and its END line.")
    };
    let body = block.body.ok_or_else(damaged)?;
    if body.contains("Proc-Type:") {
        return Err(
            Problem::new("The key uses the old encryption of OpenSSL.").hint(
                "Convert the key with `openssl pkcs8 -topk8 -v2 aes-256-cbc -in <file>` first.",
            ),
        );
    }
    let der = || {
        let content = bytes::from_base64(body).filter(|content| !content.is_empty());
        content.ok_or_else(damaged)
    };
    match block.label {
        "PRIVATE KEY" => private(&der()?),
        "ENCRYPTED PRIVATE KEY" => private(&decrypt(der()?, passphrase, control)?),
        "RSA PRIVATE KEY" => PrivateKey::from_pkcs1_der(&der()?)
            .map(|key| Key::Private(Box::new(key)))
            .map_err(|_| unusable()),
        "PUBLIC KEY" => {
            let der = der()?;
            let info = SubjectPublicKeyInfoRef::try_from(der.as_slice()).map_err(|_| damaged())?;
            check_method(info.algorithm.oid)?;
            let key = PublicKey::from_public_key_der(&der);
            key.map(Key::Public).map_err(|_| unusable())
        }
        "RSA PUBLIC KEY" => {
            let key = PublicKey::from_pkcs1_der(&der()?);
            key.map(Key::Public).map_err(|_| unusable())
        }
        "OPENSSH PRIVATE KEY" => Err(Problem::new("The key is in the form of OpenSSH.")
            .hint("Convert a copy of the key with `ssh-keygen -p -m PKCS8 -f <copy>` first.")),
        "CERTIFICATE" => Err(Problem::new("The PEM block is a certificate, not a key.")
            .hint("Extract the key with `openssl x509 -pubkey -noout -in <file>` first.")),
        label => Err(
            Problem::new(format!("The PEM block {label} is not an RSA key."))
                .hint("Paste a block with the type PRIVATE KEY or PUBLIC KEY."),
        ),
    }
}

/// Reads the structure `PrivateKeyInfo` of PKCS #8.
fn private(der: &[u8]) -> Result<Key, Problem> {
    let info = PrivateKeyInfoRef::try_from(der).map_err(|_| {
        Problem::new("The PEM block of the key is damaged.")
            .hint("Copy the complete block with its BEGIN line and its END line.")
    })?;
    check_method(info.algorithm.oid)?;
    let key = PrivateKey::from_pkcs8_der(der);
    key.map(|key| Key::Private(Box::new(key)))
        .map_err(|_| unusable())
}

fn check_method(method: ObjectIdentifier) -> Result<(), Problem> {
    if RSA_METHODS.contains(&method) {
        return Ok(());
    }
    let other = OTHER_METHODS.iter().find(|(id, _)| *id == method);
    let message = match other {
        Some((_, name)) => format!("The key is {name}, not an RSA key."),
        None => format!("The key has the type {method}, not the type of an RSA key."),
    };
    Err(Problem::new(message).hint("Paste an RSA key."))
}

fn unusable() -> Problem {
    Problem::new("The numbers of the RSA key are not usable.").hint(format!(
        "Use a complete key with two prime numbers and {} to {} bits.",
        PublicKey::MIN_SIZE,
        PublicKey::MAX_SIZE
    ))
}

/// Decrypts the structure `EncryptedPrivateKeyInfo` of PKCS #8.
fn decrypt(der: Vec<u8>, passphrase: &str, control: &Control) -> Result<Vec<u8>, Problem> {
    let unknown = || {
        Problem::new("Kogu does not know the encryption of the key.")
            .hint("Convert the key with `openssl pkcs8 -topk8 -v2 aes-256-cbc -in <file>` first.")
    };
    let info = EncryptedPrivateKeyInfoRef::try_from(der.as_slice()).map_err(|_| unknown())?;
    let parameters = info.encryption_algorithm.pbes2().ok_or_else(unknown)?;
    let is_slow = match &parameters.kdf {
        Kdf::Pbkdf2(pbkdf2) => pbkdf2.iteration_count > ITERATION_LIMIT,
        Kdf::Scrypt(scrypt) => {
            // The function needs 128 bytes for each unit of the cost and of the block size.
            let memory = scrypt
                .cost_parameter
                .saturating_mul(u64::from(scrypt.block_size))
                .saturating_mul(128);
            memory > MEMORY_LIMIT || scrypt.parallelization > PARALLELISM_LIMIT
        }
        _ => return Err(unknown()),
    };
    if is_slow {
        return Err(Problem::new(
            "The encryption of the key needs more time or memory than Kogu permits.",
        )
        .hint("Remove the passphrase with openssl first."));
    }
    if passphrase.is_empty() {
        return Err(
            Problem::new("The key is encrypted, and the passphrase is empty.")
                .hint("Type the passphrase of the key.")
                .in_field(PASSPHRASE),
        );
    }
    let passphrase = passphrase.to_owned();
    let decrypted = background::run(control, move || {
        let info = EncryptedPrivateKeyInfoRef::try_from(der.as_slice())?;
        let content = info.decrypt(passphrase)?;
        // A wrong passphrase can also lead to bytes that are not a key.
        PrivateKeyInfoRef::try_from(content.as_bytes())?;
        Ok(content.as_bytes().to_vec())
    })?;
    decrypted.map_err(|error| match error {
        pkcs8::Error::EncryptedPrivateKey(pkcs5::Error::UnsupportedAlgorithm { .. }) => unknown(),
        _ => Problem::new("The passphrase of the key is wrong.")
            .hint("Type the passphrase again.")
            .in_field(PASSPHRASE),
    })
}
