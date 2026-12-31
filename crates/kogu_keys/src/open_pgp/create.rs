//! Creates OpenPGP keys.

use std::num::NonZero;

use kogu_tool::{Choice, Control, Fact, Input, Language, Problem, Progress, Report, Text, Tone};
use pgp::{
    composed::{
        ArmorOptions, KeyType, PublicOrSecret, SignedKeyDetails, SignedSecretKey,
        SignedSecretSubKey,
    },
    crypto::{ecc_curve::ECCCurve, hash::HashAlgorithm, sym::SymmetricKeyAlgorithm},
    errors::Result as PgpResult,
    packet::{
        Features, KeyFlags, PublicKey, PublicSubkey, SecretKey, SecretSubkey, SignatureConfig,
        SignatureType, Subpacket, SubpacketData, UserId,
    },
    types::{
        CompressionAlgorithm, ExpirationDuration, KeyDetails as _, KeyVersion, Password, S2kParams,
        SignedUser, Tag, Timestamp,
    },
};
use rand::rngs::StdRng;

use super::{PASSPHRASE, key::Key, read};
use crate::{background, clock::Clock, random};

pub const KINDS: &[Choice] = &[
    Choice::new("curve25519", "Ed25519 and Curve25519"),
    Choice::new("rsa-3072", "RSA 3072"),
    Choice::new("rsa-4096", "RSA 4096"),
];

/// The extension of text with ASCII armor, which `gpg` also writes.
const EXTENSION: &str = "asc";
pub const DEFAULT_END: &str = "2-years";
pub const ENDS: &[Choice] = &[
    Choice::new("never", "Never"),
    Choice::new("1-year", "1 year"),
    Choice::new(DEFAULT_END, "2 years"),
];

/// The days of a year. `gpg` counts the same number.
const YEAR: NonZero<u32> = NonZero::new(365).expect("the number is not zero");
const TWO_YEARS: NonZero<u32> = NonZero::new(730).expect("the number is not zero");

/// The properties of a new key.
struct Plan {
    /// The type of the primary key, and the type of the subkey for encryption.
    kinds: [KeyType; 2],
    user: String,
    end: ExpirationDuration,
    passphrase: String,
}

/// Creates a key as the form describes. The function does not access `~/.gnupg`.
///
/// # Errors
///
/// Returns a problem if the name or the address has a wrong form, if the user cancels the
/// tool, or if macOS returns no random numbers.
pub fn create(input: &Input, control: &Control) -> Result<Report, Problem> {
    let kinds = match input.choice("kind") {
        "rsa-3072" => [KeyType::Rsa(3072), KeyType::Rsa(3072)],
        "rsa-4096" => [KeyType::Rsa(4096), KeyType::Rsa(4096)],
        // `gpg` before version 2.5 reads only the older form of the two types.
        _ => [
            KeyType::Ed25519Legacy,
            KeyType::ECDH(ECCCurve::Curve25519Legacy),
        ],
    };
    let plan = Plan {
        user: format!("{} <{}>", name(input)?, address(input)?),
        end: match input.choice("expires") {
            "never" => ExpirationDuration::NoExpiration,
            "1-year" => ExpirationDuration::from_days(YEAR),
            _ => ExpirationDuration::from_days(TWO_YEARS),
        },
        passphrase: input.text(PASSPHRASE).to_owned(),
        kinds,
    };
    if matches!(plan.kinds[0], KeyType::Rsa(_)) {
        control.report(Progress {
            text: "Searching for prime numbers".to_owned(),
            ..Progress::default()
        });
    }
    let texts = background::run(control, move || {
        let mut generator = random::generator()?;
        texts(&plan, &mut generator)
            .map_err(|_| Problem::new("Kogu cannot create the OpenPGP key.").hint("Try again."))
    })??;
    report(texts, control)
}

fn report(texts: Texts, control: &Control) -> Result<Report, Problem> {
    let clock = Clock::system();
    let key = Key::new(&texts.key, control)?;
    let primary = &key.primary;
    let algorithms: Vec<_> = key.parts().map(|part| part.algorithm.as_str()).collect();
    let user = key.users.first().map_or("", |user| user.text.as_str());
    let mut facts = vec![
        Fact::new("User ID", user),
        Fact::new("Type", algorithms.join(" and ")),
    ];
    facts.extend(key.private.map(read::encryption));
    facts.push(match primary.expires {
        None => Fact::new("Expires", "Never"),
        Some(end) => Fact::new("Expires", read::date_time(&clock, end)).note(clock.distance(end)),
    });
    facts.push(Fact::new("Fingerprint", &primary.fingerprint));
    facts.push(Fact::new("Key ID", &primary.id));
    let private = Text::new(
        "Private key",
        texts.private,
        Language::Pem,
        "openpgp-private-key",
    )
    .extension(EXTENSION);
    let public = Text::new(
        "Public key",
        texts.public,
        Language::Pem,
        "openpgp-public-key",
    )
    .extension(EXTENSION);
    Ok(Report::new()
        .with(private.secret())
        .with(public)
        .facts("Key", facts)
        .note(
            Tone::Plain,
            "Kogu does not store the key. Save the private key, and run `gpg --import <file>`.",
        ))
}

fn name(input: &Input) -> Result<&str, Problem> {
    let name = input.text("name").trim();
    let is_wrong = |c: char| c.is_control() || matches!(c, '<' | '>');
    if name.is_empty() || name.contains(is_wrong) {
        return Err(Problem::new("The name has a wrong form.")
            .hint("Type a name without a line break, without <, and without >.")
            .in_field("name"));
    }
    Ok(name)
}

fn address(input: &Input) -> Result<&str, Problem> {
    let address = input.text("email");
    let is_wrong =
        |c: char| c.is_control() || c.is_whitespace() || matches!(c, '<' | '>' | '(' | ')' | ',');
    let has_form = address
        .split_once('@')
        .is_some_and(|(user, host)| !user.is_empty() && !host.is_empty() && !host.contains('@'));
    if !has_form || address.contains(is_wrong) {
        return Err(Problem::new("The e-mail address has a wrong form.")
            .hint("Type an address such as alice@example.com.")
            .in_field("email"));
    }
    Ok(address)
}

/// The texts of a new key.
struct Texts {
    private: String,
    public: String,
    key: PublicOrSecret,
}

fn texts(plan: &Plan, generator: &mut StdRng) -> PgpResult<Texts> {
    let key = key(plan, generator)?;
    let options = ArmorOptions::default();
    Ok(Texts {
        private: key.to_armored_string(options.clone())?,
        public: key.to_public_key().to_armored_string(options)?,
        key: PublicOrSecret::Secret(key),
    })
}

/// Creates the two keys, and signs the user ID and the subkey. The builder of the library
/// has no field for the end of a key.
fn key(plan: &Plan, generator: &mut StdRng) -> PgpResult<SignedSecretKey> {
    let now = Timestamp::now();
    let no_password = Password::empty();
    let [kind, subkind] = &plan.kinds;

    let (public, secret) = kind.generate(generator)?;
    let public = PublicKey::new(KeyVersion::V4, kind.to_alg(), now, None, public)?;
    let mut primary = SecretKey::new(public.clone(), secret)?;
    let (subpublic, subsecret) = subkind.generate(generator)?;
    let subpublic = PublicSubkey::new(KeyVersion::V4, subkind.to_alg(), now, None, subpublic)?;
    let mut subkey = SecretSubkey::new(subpublic.clone(), subsecret)?;

    let mut flags = KeyFlags::default();
    flags.set_certify(true);
    flags.set_sign(true);
    let mut config = signature(plan, generator, &primary, now, flags, true)?;
    config
        .hashed_subpackets
        .extend(preferences().collect::<PgpResult<Vec<_>>>()?);
    let user = UserId::from_str(Default::default(), &plan.user)?;
    let certification =
        config.sign_certification(&primary, &public, &no_password, Tag::UserId, &user)?;

    let mut flags = KeyFlags::default();
    flags.set_encrypt_comms(true);
    flags.set_encrypt_storage(true);
    let config = signature(plan, generator, &primary, now, flags, false)?;
    let binding = config.sign_subkey_binding(&primary, &public, &no_password, &subpublic)?;

    if !plan.passphrase.is_empty() {
        // Each key has its own salt.
        let password = Password::from(plan.passphrase.as_str());
        let params = S2kParams::new_default(generator, KeyVersion::V4);
        primary.set_password_with_s2k(&password, params)?;
        let params = S2kParams::new_default(generator, KeyVersion::V4);
        subkey.set_password_with_s2k(&password, params)?;
    }
    let users = vec![SignedUser::new(user, vec![certification])];
    let details = SignedKeyDetails::new(Vec::new(), Vec::new(), users, Vec::new());
    let subkeys = vec![SignedSecretSubKey::new(subkey, vec![binding])];
    Ok(SignedSecretKey::new(primary, details, Vec::new(), subkeys))
}

/// Prepares the signature of the user ID or of the subkey.
fn signature(
    plan: &Plan,
    generator: &mut StdRng,
    primary: &SecretKey,
    now: Timestamp,
    flags: KeyFlags,
    is_user: bool,
) -> PgpResult<SignatureConfig> {
    let kind = if is_user {
        SignatureType::CertPositive
    } else {
        SignatureType::SubkeyBinding
    };
    let mut config = SignatureConfig::from_key(generator, primary, kind)?;
    config.hashed_subpackets = vec![
        Subpacket::regular(SubpacketData::IssuerFingerprint(primary.fingerprint()))?,
        Subpacket::regular(SubpacketData::SignatureCreationTime(now))?,
        Subpacket::regular(SubpacketData::KeyFlags(flags))?,
    ];
    if plan.end != ExpirationDuration::NoExpiration {
        let end = SubpacketData::KeyExpirationTime(plan.end);
        config.hashed_subpackets.push(Subpacket::regular(end)?);
    }
    let id = SubpacketData::IssuerKeyId(primary.legacy_key_id());
    config.unhashed_subpackets = vec![Subpacket::regular(id)?];
    Ok(config)
}

/// Returns the methods that the owner of the key can read, in the order of `gpg`.
fn preferences() -> impl Iterator<Item = PgpResult<Subpacket>> {
    let mut features = Features::new();
    features.set_seipd_v1(true);
    let ciphers = [
        SymmetricKeyAlgorithm::AES256,
        SymmetricKeyAlgorithm::AES192,
        SymmetricKeyAlgorithm::AES128,
    ];
    let hashes = [
        HashAlgorithm::Sha512,
        HashAlgorithm::Sha384,
        HashAlgorithm::Sha256,
    ];
    let compressions = [CompressionAlgorithm::ZLIB, CompressionAlgorithm::ZIP];
    [
        SubpacketData::PreferredSymmetricAlgorithms(ciphers.into_iter().collect()),
        SubpacketData::PreferredHashAlgorithms(hashes.into_iter().collect()),
        SubpacketData::PreferredCompressionAlgorithms(compressions.into_iter().collect()),
        SubpacketData::Features(features),
        SubpacketData::IsPrimary(true),
    ]
    .into_iter()
    .map(Subpacket::regular)
}
