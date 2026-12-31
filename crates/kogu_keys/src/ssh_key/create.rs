//! Creates SSH keys.

use kogu_tool::{Choice, Control, Fact, Input, Language, Problem, Progress, Report, Text, Tone};

use ssh_key::{
    Algorithm, EcdsaCurve, LineEnding, PrivateKey,
    private::{KeypairData, RsaKeypair},
};

use super::{PASSPHRASE, entry::Entry};
use crate::{background, random};

pub const KINDS: &[Choice] = &[
    Choice::new("ed25519", "Ed25519"),
    Choice::new("rsa-3072", "RSA 3072"),
    Choice::new("rsa-4096", "RSA 4096"),
    Choice::new("ecdsa-p256", "ECDSA P-256"),
    Choice::new("ecdsa-p384", "ECDSA P-384"),
];

/// The type of a new key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Ed25519,
    /// RSA with a length in bits.
    Rsa(usize),
    Ecdsa(EcdsaCurve),
}

impl Kind {
    fn of(input: &Input) -> Self {
        match input.choice("kind") {
            "rsa-3072" => Self::Rsa(3072),
            "rsa-4096" => Self::Rsa(4096),
            "ecdsa-p256" => Self::Ecdsa(EcdsaCurve::NistP256),
            "ecdsa-p384" => Self::Ecdsa(EcdsaCurve::NistP384),
            _ => Self::Ed25519,
        }
    }

    /// Returns the name of the file that `ssh` reads without a setting.
    fn file_name(self) -> &'static str {
        match self {
            Self::Ed25519 => "id_ed25519",
            Self::Rsa(_) => "id_rsa",
            Self::Ecdsa(_) => "id_ecdsa",
        }
    }
}

/// Creates a key as the form describes. The function does not access `~/.ssh`.
///
/// # Errors
///
/// Returns a problem if the comment has several lines, if the user cancels the tool, or if
/// macOS returns no random numbers.
pub fn create(input: &Input, control: &Control) -> Result<Report, Problem> {
    let kind = Kind::of(input);
    let comment = input.text("comment").trim().to_owned();
    if comment.contains(char::is_control) {
        return Err(Problem::new("The comment has more than one line.")
            .hint("Type a comment without a line break.")
            .in_field("comment"));
    }
    let passphrase = input.text(PASSPHRASE).to_owned();
    if matches!(kind, Kind::Rsa(_)) {
        control.report(Progress {
            text: "Searching for prime numbers".to_owned(),
            ..Progress::default()
        });
    }
    let pair = background::run(control, move || pair(kind, &comment, &passphrase))??;

    let mut facts = vec![Fact::new("Type", pair.entry.kind())];
    facts.extend(
        pair.entry
            .bits()
            .map(|bits| Fact::new("Length", format!("{bits} bits"))),
    );
    facts.push(match &pair.encryption {
        Some(cipher) => Fact::new("Encryption", cipher),
        None => Fact::new("Encryption", "None").note("whoever has the file can use the key"),
    });
    facts.push(Fact::new("SHA-256 fingerprint", pair.entry.sha256()));
    facts.extend(
        pair.entry
            .md5()
            .map(|md5| Fact::new("MD5 fingerprint", md5)),
    );

    let name = kind.file_name();
    let public_name = match kind {
        Kind::Ed25519 => "id_ed25519-public",
        Kind::Rsa(_) => "id_rsa-public",
        Kind::Ecdsa(_) => "id_ecdsa-public",
    };
    Ok(Report::new()
        .with(Text::new("Private key", pair.private, Language::Pem, name).secret())
        .with(Text::new(
            "Public key",
            pair.public,
            Language::Plain,
            public_name,
        ))
        .facts("Key", facts)
        .note(
            Tone::Plain,
            format!(
                "Save the private key as ~/.ssh/{name} without an extension, and run \
                 `chmod 600 ~/.ssh/{name}`."
            ),
        )
        .note(
            Tone::Plain,
            "Add the public key to ~/.ssh/authorized_keys on the server.",
        ))
}

/// The two parts of a new key.
struct Pair {
    private: String,
    public: String,
    entry: Entry,
    /// The method of the encryption.
    encryption: Option<String>,
}

fn pair(kind: Kind, comment: &str, passphrase: &str) -> Result<Pair, Problem> {
    let failed = || Problem::new("Kogu cannot create the SSH key.").hint("Try again.");
    let mut generator = random::generator()?;
    let mut key = match kind {
        Kind::Ed25519 => PrivateKey::random(&mut generator, Algorithm::Ed25519),
        Kind::Ecdsa(curve) => PrivateKey::random(&mut generator, Algorithm::Ecdsa { curve }),
        Kind::Rsa(length) => RsaKeypair::random(&mut generator, length)
            .and_then(|pair| PrivateKey::new(KeypairData::from(pair), "")),
    }
    .map_err(|_| failed())?;
    key.set_comment(comment);
    let public = key.public_key().to_openssh().map_err(|_| failed())?;
    let entry = Entry::new(1, key.public_key().key_data().clone(), comment);
    let mut encryption = None;
    if !passphrase.is_empty() {
        key = key
            .encrypt(&mut generator, passphrase)
            .map_err(|_| failed())?;
        encryption = Some(key.cipher().as_str().to_owned());
    }
    let private = key.to_openssh(LineEnding::LF).map_err(|_| failed())?;
    Ok(Pair {
        private: private.to_string(),
        public: format!("{public}\n"),
        entry,
        encryption,
    })
}
