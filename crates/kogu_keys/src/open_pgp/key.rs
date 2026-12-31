//! Collects the properties of an OpenPGP key from its signatures.

use std::cmp::Reverse;

use kogu_tool::{Control, Problem};
use pgp::{
    composed::{PublicOrSecret, SignedKeyDetails},
    crypto::ecc_curve::ECCCurve,
    packet::{KeyFlags, PublicKey, PublicSubkey, RevocationCode, Signature, SignatureType},
    types::{
        KeyDetails, KeyVersion, PublicParams, S2kParams, SecretParams, SignedUser, StringToKey, Tag,
    },
};
use rsa::traits::PublicKeyParts as _;

/// The shortest RSA key or DSA key that is safe, in bits. NIST SP 800-131A excludes shorter
/// keys.
const SAFE_BITS: u32 = 2048;
/// The number of seconds of a day.
const DAY: i64 = 86_400;

/// A key with its user IDs and its subkeys.
#[derive(Debug)]
pub struct Key {
    /// The primary user ID is the first one.
    pub users: Vec<User>,
    pub primary: Part,
    pub subkeys: Vec<Part>,
    /// `None` means that the key is public.
    pub private: Option<Private>,
    /// The reason of a revocation with a valid signature.
    pub revocation: Option<String>,
    /// The key contains a revocation, and its signature is not valid.
    pub has_other_revocation: bool,
}

#[derive(Debug)]
pub struct User {
    pub text: String,
    pub created: Option<i64>,
    pub is_revoked: bool,
    /// The key signed the user ID.
    pub is_verified: bool,
    is_primary: bool,
}

/// The primary key or a subkey.
#[derive(Debug)]
pub struct Part {
    pub algorithm: String,
    pub is_weak: bool,
    pub uses: String,
    pub created: i64,
    pub expires: Option<i64>,
    pub is_revoked: bool,
    /// The primary key signed the use and the end.
    pub is_verified: bool,
    pub fingerprint: String,
    pub id: String,
}

/// The private part of a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Private {
    pub is_encrypted: bool,
    /// The file contains the private part of the primary key.
    pub has_primary: bool,
}

/// The state of a part at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Valid,
    Expired,
    Revoked,
    /// The primary key did not sign the part.
    Unverified,
}

impl State {
    pub fn name(self) -> &'static str {
        match self {
            Self::Valid => "Valid",
            Self::Expired => "Expired",
            Self::Revoked => "Revoked",
            Self::Unverified => "Unverified",
        }
    }
}

impl Key {
    /// Examines a key. The function verifies only the signatures of the key itself.
    ///
    /// # Errors
    ///
    /// Returns a problem if the user cancels the tool.
    pub fn new(source: &PublicOrSecret, control: &Control) -> Result<Self, Problem> {
        let (primary, details, private) = match source {
            PublicOrSecret::Public(key) => (&key.primary_key, &key.details, None),
            PublicOrSecret::Secret(key) => {
                let main = key.primary_key.secret_params();
                let subkeys = key.secret_subkeys.iter();
                let private = Private {
                    is_encrypted: is_encrypted(main)
                        || subkeys.map(|key| key.key.secret_params()).any(is_encrypted),
                    has_primary: !is_missing(main),
                };
                (key.primary_key.public_key(), &key.details, Some(private))
            }
        };
        let mut users = Vec::new();
        for user in &details.users {
            control.check()?;
            users.push(examine_user(user, primary));
        }
        // The first user ID of the sorted list is the primary one, as in `gpg`.
        users.sort_by_key(|(user, _)| {
            let is_valid = user.is_verified && !user.is_revoked;
            Reverse((is_valid, user.is_primary, user.created))
        });
        let user = users.first().and_then(|(_, binding)| *binding);
        let direct = newest(
            &details.direct_signatures,
            primary,
            is_direct,
            |signature| signature.verify_key(primary).is_ok(),
        );
        // A key of version 6 has its properties in the direct signature.
        let bindings = if primary.version() == KeyVersion::V6 {
            [direct, user]
        } else {
            [user, direct]
        };
        let mut part = Part::new(primary, &bindings);
        if let Some(days) = primary.legacy_v3_expiration_days().filter(|days| *days > 0) {
            part.expires = Some(part.created + i64::from(days) * DAY);
        }
        let revocation = revocation(details, primary);
        part.is_revoked = revocation.is_some();

        let mut subkeys = Vec::new();
        for (subkey, signatures) in signed_subkeys(source) {
            control.check()?;
            subkeys.push(examine_subkey(subkey, signatures, primary));
        }
        Ok(Self {
            users: users.into_iter().map(|(user, _)| user).collect(),
            has_other_revocation: revocation.is_none() && !details.revocation_signatures.is_empty(),
            primary: part,
            subkeys,
            private,
            revocation,
        })
    }

    /// Returns the primary key and the subkeys.
    pub fn parts(&self) -> impl Iterator<Item = &Part> {
        std::iter::once(&self.primary).chain(&self.subkeys)
    }
}

/// Returns the public part of each subkey with its signatures.
fn signed_subkeys(source: &PublicOrSecret) -> Vec<(&PublicSubkey, &[Signature])> {
    let (secret, public) = match source {
        PublicOrSecret::Public(key) => (&[][..], &key.public_subkeys),
        PublicOrSecret::Secret(key) => (&key.secret_subkeys[..], &key.public_subkeys),
    };
    let secret = secret
        .iter()
        .map(|subkey| (subkey.key.public_key(), &subkey.signatures[..]));
    let public = public
        .iter()
        .map(|subkey| (&subkey.key, &subkey.signatures[..]));
    secret.chain(public).collect()
}

/// A signature that contains the properties of a part.
#[derive(Clone, Copy, Debug)]
struct Binding<'a> {
    signature: &'a Signature,
    is_verified: bool,
}

impl Part {
    /// Reads each property from the first signature that contains it.
    fn new(key: &impl KeyDetails, bindings: &[Option<Binding<'_>>]) -> Self {
        let created = i64::from(key.created_at().as_secs());
        let bindings = || bindings.iter().flatten();
        let end = bindings().find_map(|binding| binding.signature.key_expiration_time());
        let flags = bindings()
            .map(|binding| binding.signature.key_flags())
            .find(|flags| *flags != KeyFlags::default());
        let (algorithm, is_weak) = algorithm(key);
        Self {
            algorithm,
            is_weak,
            uses: flags.map(|flags| uses(&flags)).unwrap_or_default(),
            created,
            expires: end
                .and_then(|end| end.as_secs())
                .map(|seconds| created + i64::from(seconds)),
            is_revoked: false,
            is_verified: bindings().next().is_some_and(|binding| binding.is_verified),
            fingerprint: format!("{:X}", key.fingerprint()),
            id: key.legacy_key_id().to_string().to_uppercase(),
        }
    }

    /// Returns the state at a time in seconds after 1970.
    pub fn state(&self, now: i64) -> State {
        if self.is_revoked {
            State::Revoked
        } else if self.expires.is_some_and(|end| end <= now) {
            State::Expired
        } else if self.is_verified {
            State::Valid
        } else {
            State::Unverified
        }
    }
}

fn examine_user<'a>(user: &'a SignedUser, primary: &PublicKey) -> (User, Option<Binding<'a>>) {
    let verify = |signature: &Signature| {
        let result = signature.verify_certification(primary, Tag::UserId, &user.id);
        result.is_ok()
    };
    let binding = newest(&user.signatures, primary, is_certification, verify);
    let created = binding.and_then(|binding| time(binding.signature));
    // A newer signature of the owner cancels an older revocation.
    let revocation = newest(&user.signatures, primary, is_user_revocation, verify);
    let is_revoked = revocation
        .is_some_and(|revocation| revocation.is_verified && time(revocation.signature) >= created);
    let result = User {
        text: one_line(user.id.id()),
        created,
        is_revoked,
        is_verified: binding.is_some_and(|binding| binding.is_verified),
        is_primary: binding.is_some_and(|binding| binding.signature.is_primary()),
    };
    (result, binding)
}

fn examine_subkey(key: &PublicSubkey, signatures: &[Signature], primary: &PublicKey) -> Part {
    let verify = |signature: &Signature| signature.verify_subkey_binding(primary, key).is_ok();
    let is_binding = |kind| kind == SignatureType::SubkeyBinding;
    let is_revocation = |kind| kind == SignatureType::SubkeyRevocation;
    let binding = newest(signatures, primary, is_binding, verify);
    let revocation = newest(signatures, primary, is_revocation, verify);
    let mut part = Part::new(key, &[binding]);
    part.is_revoked = revocation.is_some_and(|revocation| revocation.is_verified);
    part
}

/// Returns the reason of a revocation of the complete key.
fn revocation(details: &SignedKeyDetails, primary: &PublicKey) -> Option<String> {
    let verify = |signature: &Signature| signature.verify_key(primary).is_ok();
    let signatures = &details.revocation_signatures;
    let is_revocation = |kind| kind == SignatureType::KeyRevocation;
    let revocation = newest(signatures, primary, is_revocation, verify)?;
    if !revocation.is_verified {
        return None;
    }
    let reason = match revocation.signature.revocation_reason_code() {
        Some(RevocationCode::KeySuperseded) => "superseded",
        Some(RevocationCode::KeyCompromised) => "compromised",
        Some(RevocationCode::KeyRetired) => "retired",
        _ => "",
    };
    let text = revocation.signature.revocation_reason_string();
    let text = text.map(|text| one_line(text)).unwrap_or_default();
    let parts: Vec<_> = [reason, &text]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect();
    Some(parts.join(", "))
}

/// Returns the newest valid signature of the key itself. Without a valid signature, the
/// function returns the newest one.
fn newest<'a>(
    signatures: &'a [Signature],
    primary: &PublicKey,
    is_wanted: impl Fn(SignatureType) -> bool,
    verify: impl Fn(&Signature) -> bool,
) -> Option<Binding<'a>> {
    let mut found: Vec<_> = signatures
        .iter()
        .filter(|signature| signature.typ().is_some_and(&is_wanted) && is_own(signature, primary))
        .collect();
    found.sort_by_key(|signature| Reverse(time(signature)));
    let valid = found.iter().find(|signature| verify(signature));
    let is_verified = valid.is_some();
    let signature = valid.or(found.first())?;
    Some(Binding {
        signature,
        is_verified,
    })
}

/// Tells if a signature names `primary` as its author.
fn is_own(signature: &Signature, primary: &PublicKey) -> bool {
    let fingerprints = signature.issuer_fingerprint();
    let ids = signature.issuer_key_id();
    if fingerprints.is_empty() {
        return ids.is_empty() || ids.contains(&&primary.legacy_key_id());
    }
    fingerprints.contains(&&primary.fingerprint())
}

fn is_certification(kind: SignatureType) -> bool {
    matches!(
        kind,
        SignatureType::CertGeneric
            | SignatureType::CertPersona
            | SignatureType::CertCasual
            | SignatureType::CertPositive
    )
}

fn is_user_revocation(kind: SignatureType) -> bool {
    kind == SignatureType::CertRevocation
}

fn is_direct(kind: SignatureType) -> bool {
    kind == SignatureType::Key
}

fn time(signature: &Signature) -> Option<i64> {
    signature.created().map(|time| i64::from(time.as_secs()))
}

/// Returns a text without control characters.
fn one_line(bytes: &[u8]) -> String {
    let replace = |c: char| {
        if c.is_control() {
            char::REPLACEMENT_CHARACTER
        } else {
            c
        }
    };
    String::from_utf8_lossy(bytes)
        .chars()
        .map(replace)
        .collect()
}

fn uses(flags: &KeyFlags) -> String {
    let uses = [
        (flags.certify(), "Certify"),
        (flags.sign(), "Sign"),
        (flags.encrypt_comms() || flags.encrypt_storage(), "Encrypt"),
        (flags.authentication(), "Authenticate"),
        (flags.timestamping(), "Timestamp"),
    ];
    let uses: Vec<_> = uses
        .into_iter()
        .filter_map(|(is_on, name)| is_on.then_some(name))
        .collect();
    uses.join(", ")
}

/// Returns the name of the algorithm, and tells if the key is too short.
fn algorithm(key: &impl KeyDetails) -> (String, bool) {
    let with_length = |name: &str, bits: u32| (format!("{name} {bits}"), bits < SAFE_BITS);
    let name = match key.public_params() {
        PublicParams::RSA(key) => return with_length("RSA", key.key.n().bit_width()),
        PublicParams::DSA(key) => return with_length("DSA", key.key.components().p().bit_width()),
        PublicParams::ECDSA(key) => format!("ECDSA {}", curve(&key.curve())),
        PublicParams::ECDH(key) => match key.curve_params.curve() {
            ECCCurve::Curve25519Legacy => "Curve25519".to_owned(),
            other => format!("ECDH {}", curve(&other)),
        },
        PublicParams::EdDSALegacy(key) => curve(&key.curve()),
        PublicParams::Elgamal(_) => "Elgamal".to_owned(),
        PublicParams::Ed25519(_) => "Ed25519".to_owned(),
        PublicParams::X25519(_) => "X25519".to_owned(),
        PublicParams::X448(_) => "X448".to_owned(),
        PublicParams::Ed448(_) => "Ed448".to_owned(),
        _ => format!("Algorithm {}", u8::from(key.algorithm())),
    };
    (name, false)
}

fn curve(curve: &ECCCurve) -> String {
    match curve {
        ECCCurve::Ed25519Legacy => "Ed25519".to_owned(),
        ECCCurve::Unknown(_) => curve.oid_str(),
        _ => curve.name().trim_start_matches("NIST ").to_owned(),
    }
}

fn is_encrypted(params: &SecretParams) -> bool {
    params.is_encrypted() && !is_missing(params)
}

/// Tells if the packet contains only a mark for a private key at another place. `gpg`
/// writes the mark for a missing primary key and for a key on a card.
fn is_missing(params: &SecretParams) -> bool {
    let SecretParams::Encrypted(params) = params else {
        return false;
    };
    match params.string_to_key_params() {
        S2kParams::Cfb { s2k, .. }
        | S2kParams::MalleableCfb { s2k, .. }
        | S2kParams::Aead { s2k, .. } => matches!(s2k, StringToKey::Private { .. }),
        S2kParams::Unprotected | S2kParams::LegacyCfb { .. } => false,
    }
}
