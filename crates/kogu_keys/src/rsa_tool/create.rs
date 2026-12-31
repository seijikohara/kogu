//! Creates RSA keys.

use kogu_tool::{Choice, Control, Fact, Input, Language, Problem, Progress, Report, Text, format};
use pkcs8::{
    EncodePrivateKey as _, EncodePublicKey as _, LineEnding, PrivateKeyInfoRef,
    pkcs5::pbes2::Parameters,
};
use rand::Rng as _;
use rsa::{PrivateKey, PublicKey, pkcs1::EncodeRsaPrivateKey as _};
use sha2::{Digest as _, Sha256};

use super::key::{PASSPHRASE, bits};
use crate::{background, bytes, random};

/// The choices for the length. The values are the numbers of bits.
pub const LENGTHS: &[Choice] = &[
    Choice::new("2048", "2048 bits"),
    Choice::new("3072", "3072 bits"),
    Choice::new("4096", "4096 bits"),
];
pub const PKCS8: &str = "pkcs8";
pub const PKCS1: &str = "pkcs1";
pub const FORMS: &[Choice] = &[Choice::new(PKCS8, "PKCS #8"), Choice::new(PKCS1, "PKCS #1")];

/// The iterations of PBKDF2 with SHA-256 in the Password Storage Cheat Sheet of OWASP.
const ITERATIONS: u32 = 600_000;
/// The length of the salt, in bytes. RFC 8018 requires at least 8 bytes.
const SALT_LENGTH: usize = 16;
/// The length of a block of AES, in bytes.
const BLOCK_LENGTH: usize = 16;

/// The two parts of a new key as PEM texts.
pub struct Pair {
    pub private: String,
    pub public: String,
    pub key: PublicKey,
}

/// Creates a key as the form describes.
///
/// # Errors
///
/// Returns a problem if the user cancels the tool, or if macOS returns no random numbers.
pub fn create(input: &Input, control: &Control) -> Result<Report, Problem> {
    let length = match input.choice("bits") {
        "2048" => 2048,
        "4096" => 4096,
        _ => 3072,
    };
    let form = input.choice("form");
    // The field is absent for PKCS #1, but its value stays in the input.
    let passphrase = match form {
        PKCS1 => String::new(),
        _ => input.text(PASSPHRASE).to_owned(),
    };
    let is_encrypted = !passphrase.is_empty();
    control.report(Progress {
        text: "Searching for prime numbers".to_owned(),
        ..Progress::default()
    });
    let pair = background::run(control, move || pair(length, form, &passphrase))??;

    let encryption = if is_encrypted {
        let iterations = format::number(u64::from(ITERATIONS));
        Fact::new("Encryption", "AES-256-CBC")
            .note(format!("PBKDF2 with SHA-256, {iterations} iterations"))
    } else {
        Fact::new("Encryption", "None").note("whoever has the file can use the key")
    };
    let title = match form {
        PKCS1 => "Private key, PKCS #1",
        _ => "Private key, PKCS #8",
    };
    let facts = vec![
        Fact::new("Type", format!("RSA, {} bits", bits(&pair.key))),
        encryption,
        Fact::new("SHA-256 fingerprint", fingerprint(&pair.key)?)
            .note("of the public key in DER form"),
    ];
    Ok(Report::new()
        .with(Text::new(title, pair.private, Language::Pem, "private-key").secret())
        .with(Text::new(
            "Public key",
            pair.public,
            Language::Pem,
            "public-key",
        ))
        .facts("Key", facts))
}

/// Creates a key with `length` bits. An empty passphrase means no encryption.
///
/// # Errors
///
/// Returns a problem if macOS returns no random numbers, or if the library fails.
pub fn pair(length: usize, form: &str, passphrase: &str) -> Result<Pair, Problem> {
    let mut generator = random::generator()?;
    let failed = || Problem::new("Kogu cannot write the new key as PEM text.");
    let private = PrivateKey::new(&mut generator, length)
        .map_err(|_| Problem::new("Kogu found no prime numbers for the key.").hint("Try again."))?;
    let text = if form == PKCS1 {
        private.to_pkcs1_pem(LineEnding::LF).map_err(|_| failed())?
    } else if passphrase.is_empty() {
        private.to_pkcs8_pem(LineEnding::LF).map_err(|_| failed())?
    } else {
        // The default of the library is scrypt, which the openssl of macOS cannot read.
        let mut salt = [0; SALT_LENGTH];
        let mut start = [0; BLOCK_LENGTH];
        generator.fill_bytes(&mut salt);
        generator.fill_bytes(&mut start);
        let parameters = Parameters::generate_pbkdf2_sha256_aes256cbc(ITERATIONS, &salt, start)
            .map_err(|_| failed())?;
        let document = private.to_pkcs8_der().map_err(|_| failed())?;
        let info = PrivateKeyInfoRef::try_from(document.as_bytes()).map_err(|_| failed())?;
        let encrypted = info.encrypt_with_params(parameters, passphrase);
        encrypted
            .map_err(|_| failed())?
            .to_pem("ENCRYPTED PRIVATE KEY", LineEnding::LF)
            .map_err(|_| failed())?
    };
    let key = private.to_public_key();
    let public = key
        .to_public_key_pem(LineEnding::LF)
        .map_err(|_| failed())?;
    Ok(Pair {
        private: text.to_string(),
        public,
        key,
    })
}

/// Returns the SHA-256 hash of the structure `SubjectPublicKeyInfo`.
///
/// # Errors
///
/// Returns a problem if the library cannot write the structure.
pub fn fingerprint(key: &PublicKey) -> Result<String, Problem> {
    let der = key
        .to_public_key_der()
        .map_err(|_| Problem::new("Kogu cannot write the public key in DER form."))?;
    Ok(bytes::hex_with_colons(&Sha256::digest(der.as_bytes())))
}
