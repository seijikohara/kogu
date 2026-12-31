//! Public and private keys, and their signatures.

use std::fmt;

use ed25519_dalek::pkcs8::{DecodePrivateKey as _, DecodePublicKey as _};
use hmac::{Hmac, KeyInit as _, Mac as _};
use p256::ecdsa::signature::{
    Signer as _,
    hazmat::{PrehashSigner as _, PrehashVerifier as _},
};
use rsa::{
    BoxedUint, Pss,
    pkcs1::{DecodeRsaPrivateKey as _, DecodeRsaPublicKey as _},
    traits::PublicKeyParts as _,
};
use sha1::Sha1;
use sha2::{Digest as _, Sha256, Sha384, Sha512};

/// Evaluates an expression with the type of a hash function.
macro_rules! with_hash {
    ($hash:expr, $type:ident => $result:expr) => {
        match $hash {
            Hash::Sha1 => {
                type $type = Sha1;
                $result
            }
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

/// The shortest RSA key that current rules accept, in bits. NIST SP 800-131A forbids
/// shorter keys since 2014.
pub const SHORTEST_RSA_KEY: usize = 2048;

/// The hash function of a signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hash {
    Sha1,
    Sha256,
    Sha384,
    Sha512,
}

impl Hash {
    /// Returns the length of the hash, in bytes.
    pub fn length(self) -> usize {
        with_hash!(self, H => H::output_size())
    }

    fn of(self, message: &[u8]) -> Vec<u8> {
        with_hash!(self, H => H::digest(message).to_vec())
    }
}

/// How a signature of an elliptic curve contains its two numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Numbers {
    /// As two integers of ASN.1. Certificates use the form.
    Der,
    /// With a fixed length and without a separator. JSON Web Tokens use the form.
    Fixed,
}

/// The method of a signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    /// RSA with the padding of PKCS #1 v1.5.
    RsaPkcs1(Hash),
    /// RSA with the padding PSS. The salt has a length in bytes.
    RsaPss { hash: Hash, salt: usize },
    /// ECDSA with the curve of the key.
    Ecdsa { hash: Hash, numbers: Numbers },
    /// Ed25519.
    Ed25519,
}

/// An elliptic curve of NIST.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    P256,
    P384,
    P521,
}

impl Curve {
    /// Returns the length of a coordinate, in bytes.
    pub fn length(self) -> usize {
        match self {
            Self::P256 => 32,
            Self::P384 => 48,
            Self::P521 => 66,
        }
    }

    /// Returns the name in a certificate and in a JSON Web Key.
    pub fn name(self) -> &'static str {
        match self {
            Self::P256 => "P-256",
            Self::P384 => "P-384",
            Self::P521 => "P-521",
        }
    }
}

/// The type of a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyKind {
    /// RSA with the length of the modulus, in bits.
    Rsa(usize),
    Ec(Curve),
    Ed25519,
}

impl fmt::Display for KeyKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rsa(bits) => write!(formatter, "RSA, {bits} bits"),
            Self::Ec(curve) => write!(formatter, "Elliptic curve {}", curve.name()),
            Self::Ed25519 => formatter.write_str("Ed25519"),
        }
    }
}

/// A key that checks signatures.
#[derive(Clone, Debug)]
pub enum PublicKey {
    Rsa(rsa::PublicKey),
    P256(p256::ecdsa::VerifyingKey),
    P384(p384::ecdsa::VerifyingKey),
    P521(p521::ecdsa::VerifyingKey),
    Ed25519(ed25519_dalek::VerifyingKey),
}

impl PublicKey {
    /// Reads the structure `SubjectPublicKeyInfo` of a certificate and of the PEM type
    /// `PUBLIC KEY`.
    pub fn from_spki(der: &[u8]) -> Option<Self> {
        let rsa = rsa::PublicKey::from_public_key_der(der).map(Self::Rsa);
        rsa.ok()
            .or_else(|| {
                let key = p256::ecdsa::VerifyingKey::from_public_key_der(der);
                key.ok().map(Self::P256)
            })
            .or_else(|| {
                let key = p384::ecdsa::VerifyingKey::from_public_key_der(der);
                key.ok().map(Self::P384)
            })
            .or_else(|| {
                let key = p521::ecdsa::VerifyingKey::from_public_key_der(der);
                key.ok().map(Self::P521)
            })
            .or_else(|| {
                let key = ed25519_dalek::VerifyingKey::from_public_key_der(der);
                key.ok().map(Self::Ed25519)
            })
    }

    /// Reads the PEM type `RSA PUBLIC KEY`.
    pub fn from_pkcs1(der: &[u8]) -> Option<Self> {
        rsa::PublicKey::from_pkcs1_der(der).ok().map(Self::Rsa)
    }

    /// Creates an RSA key from its two numbers with the first byte at the start.
    pub fn from_rsa_numbers(modulus: &[u8], exponent: &[u8]) -> Option<Self> {
        let key = rsa::PublicKey::new(number(modulus), number(exponent));
        key.ok().map(Self::Rsa)
    }

    /// Creates a key from an uncompressed point. The point starts with the byte 4.
    pub fn from_point(curve: Curve, point: &[u8]) -> Option<Self> {
        match curve {
            Curve::P256 => p256::ecdsa::VerifyingKey::from_sec1_bytes(point)
                .ok()
                .map(Self::P256),
            Curve::P384 => p384::ecdsa::VerifyingKey::from_sec1_bytes(point)
                .ok()
                .map(Self::P384),
            Curve::P521 => p521::ecdsa::VerifyingKey::from_sec1_bytes(point)
                .ok()
                .map(Self::P521),
        }
    }

    /// Creates a key of Ed25519 from its 32 bytes.
    pub fn from_ed25519(bytes: &[u8]) -> Option<Self> {
        let key = ed25519_dalek::VerifyingKey::from_bytes(bytes.try_into().ok()?);
        key.ok().map(Self::Ed25519)
    }

    /// Returns the type of the key.
    pub fn kind(&self) -> KeyKind {
        match self {
            Self::Rsa(key) => KeyKind::Rsa(key.n().bit_width_vartime() as usize),
            Self::P256(_) => KeyKind::Ec(Curve::P256),
            Self::P384(_) => KeyKind::Ec(Curve::P384),
            Self::P521(_) => KeyKind::Ec(Curve::P521),
            Self::Ed25519(_) => KeyKind::Ed25519,
        }
    }

    /// Returns whether the signature belongs to the message. `None` means that the key
    /// has another type than the method.
    pub fn verifies(&self, scheme: Scheme, message: &[u8], signature: &[u8]) -> Option<bool> {
        macro_rules! ecdsa {
            ($key:expr, $curve:ident, $hash:expr, $numbers:expr) => {{
                let signature = match $numbers {
                    Numbers::Der => $curve::ecdsa::Signature::from_der(signature),
                    Numbers::Fixed => $curve::ecdsa::Signature::from_slice(signature),
                };
                let hash = $hash.of(message);
                signature.is_ok_and(|signature| $key.verify_prehash(&hash, &signature).is_ok())
            }};
        }
        let is_valid = match (self, scheme) {
            (Self::Rsa(key), Scheme::RsaPkcs1(hash)) => {
                with_hash!(hash, H => key.pkcs1v15_verify::<H>(message, signature).is_ok())
            }
            (Self::Rsa(key), Scheme::RsaPss { hash, salt }) => with_hash!(hash, H => {
                let padding = Pss::<H>::new_with_salt(salt);
                key.verify(padding, &H::digest(message), signature).is_ok()
            }),
            (Self::P256(key), Scheme::Ecdsa { hash, numbers }) => ecdsa!(key, p256, hash, numbers),
            (Self::P384(key), Scheme::Ecdsa { hash, numbers }) => ecdsa!(key, p384, hash, numbers),
            (Self::P521(key), Scheme::Ecdsa { hash, numbers }) => ecdsa!(key, p521, hash, numbers),
            (Self::Ed25519(key), Scheme::Ed25519) => {
                let signature = ed25519_dalek::Signature::from_slice(signature);
                signature.is_ok_and(|signature| key.verify_strict(message, &signature).is_ok())
            }
            _ => return None,
        };
        Some(is_valid)
    }
}

/// A key that signs. The output of `Debug` contains only the type.
pub enum PrivateKey {
    Rsa(Box<rsa::PrivateKey>),
    P256(p256::ecdsa::SigningKey),
    P384(p384::ecdsa::SigningKey),
    P521(p521::ecdsa::SigningKey),
    Ed25519(Box<ed25519_dalek::SigningKey>),
}

impl fmt::Debug for PrivateKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "PrivateKey({})", self.public().kind())
    }
}

/// The numbers of an RSA key with the first byte at the start.
#[derive(Clone, Copy)]
pub struct RsaNumbers<'a> {
    pub modulus: &'a [u8],
    pub public_exponent: &'a [u8],
    pub private_exponent: &'a [u8],
    pub primes: [&'a [u8]; 2],
}

impl PrivateKey {
    /// Reads the PEM type `PRIVATE KEY`.
    pub fn from_pkcs8(der: &[u8]) -> Option<Self> {
        let rsa = rsa::PrivateKey::from_pkcs8_der(der);
        rsa.map(|key| Self::Rsa(Box::new(key)))
            .ok()
            .or_else(|| {
                let key = p256::ecdsa::SigningKey::from_pkcs8_der(der);
                key.ok().map(Self::P256)
            })
            .or_else(|| {
                let key = p384::ecdsa::SigningKey::from_pkcs8_der(der);
                key.ok().map(Self::P384)
            })
            .or_else(|| {
                let key = p521::ecdsa::SigningKey::from_pkcs8_der(der);
                key.ok().map(Self::P521)
            })
            .or_else(|| {
                let key = ed25519_dalek::SigningKey::from_pkcs8_der(der);
                key.ok().map(|key| Self::Ed25519(Box::new(key)))
            })
    }

    /// Reads the PEM type `RSA PRIVATE KEY`.
    pub fn from_pkcs1(der: &[u8]) -> Option<Self> {
        let key = rsa::PrivateKey::from_pkcs1_der(der);
        key.ok().map(|key| Self::Rsa(Box::new(key)))
    }

    /// Reads the PEM type `EC PRIVATE KEY`.
    pub fn from_sec1(der: &[u8]) -> Option<Self> {
        let p256 = p256::SecretKey::from_sec1_der(der);
        p256.map(|key| Self::P256(key.into()))
            .ok()
            .or_else(|| {
                let key = p384::SecretKey::from_sec1_der(der);
                key.ok().map(|key| Self::P384(key.into()))
            })
            .or_else(|| {
                let key = p521::SecretKey::from_sec1_der(der);
                key.ok().map(|key| Self::P521(key.into()))
            })
    }

    /// Creates an RSA key from its numbers.
    pub fn from_rsa_numbers(numbers: RsaNumbers<'_>) -> Option<Self> {
        let key = rsa::PrivateKey::from_components(
            number(numbers.modulus),
            number(numbers.public_exponent),
            number(numbers.private_exponent),
            numbers.primes.map(number).to_vec(),
        );
        key.ok().map(|key| Self::Rsa(Box::new(key)))
    }

    /// Creates a key from the secret number of an elliptic curve.
    pub fn from_scalar(curve: Curve, scalar: &[u8]) -> Option<Self> {
        match curve {
            Curve::P256 => {
                let key = p256::ecdsa::SigningKey::from_slice(scalar);
                key.ok().map(Self::P256)
            }
            Curve::P384 => {
                let key = p384::ecdsa::SigningKey::from_slice(scalar);
                key.ok().map(Self::P384)
            }
            Curve::P521 => {
                let key = p521::ecdsa::SigningKey::from_slice(scalar);
                key.ok().map(Self::P521)
            }
        }
    }

    /// Creates a key of Ed25519 from its 32 secret bytes.
    pub fn from_ed25519(bytes: &[u8]) -> Option<Self> {
        let key = ed25519_dalek::SigningKey::from_bytes(bytes.try_into().ok()?);
        Some(Self::Ed25519(Box::new(key)))
    }

    /// Returns the key that checks the signatures of the key.
    pub fn public(&self) -> PublicKey {
        match self {
            Self::Rsa(key) => PublicKey::Rsa(key.to_public_key()),
            Self::P256(key) => PublicKey::P256(*key.verifying_key()),
            Self::P384(key) => PublicKey::P384(*key.verifying_key()),
            Self::P521(key) => PublicKey::P521(*key.verifying_key()),
            Self::Ed25519(key) => PublicKey::Ed25519(key.verifying_key()),
        }
    }

    /// Signs a message. `None` means that the key has another type than the method, or
    /// that an RSA key is too short for it.
    pub fn sign(&self, scheme: Scheme, message: &[u8]) -> Option<Vec<u8>> {
        macro_rules! ecdsa {
            ($key:expr, $curve:ident, $hash:expr, $numbers:expr) => {{
                let hash = $hash.of(message);
                let signature: $curve::ecdsa::Signature = $key.sign_prehash(&hash).ok()?;
                match $numbers {
                    Numbers::Der => signature.to_der().as_bytes().to_vec(),
                    Numbers::Fixed => signature.to_vec(),
                }
            }};
        }
        let signature = match (self, scheme) {
            (Self::Rsa(key), Scheme::RsaPkcs1(hash)) => {
                with_hash!(hash, H => key.pkcs1v15_sign::<H>(message).ok()?)
            }
            // The salt has the length of the hash, as RFC 7518 requires.
            (Self::Rsa(key), Scheme::RsaPss { hash, salt }) if salt == hash.length() => {
                with_hash!(hash, H => key.pss_sign::<H>(message).ok()?)
            }
            (Self::P256(key), Scheme::Ecdsa { hash, numbers }) => ecdsa!(key, p256, hash, numbers),
            (Self::P384(key), Scheme::Ecdsa { hash, numbers }) => ecdsa!(key, p384, hash, numbers),
            (Self::P521(key), Scheme::Ecdsa { hash, numbers }) => ecdsa!(key, p521, hash, numbers),
            (Self::Ed25519(key), Scheme::Ed25519) => key.sign(message).to_bytes().to_vec(),
            _ => return None,
        };
        Some(signature)
    }
}

/// Reads a number with the first byte at the start.
fn number(bytes: &[u8]) -> BoxedUint {
    // The library compares the lengths of the numbers, so zeros at the start are wrong.
    let start = bytes.iter().position(|byte| *byte != 0);
    BoxedUint::from_be_slice_vartime(&bytes[start.unwrap_or(bytes.len())..])
}

/// Calculates the HMAC of a message.
pub fn hmac(hash: Hash, secret: &[u8], message: &[u8]) -> Vec<u8> {
    with_hash!(hash, H => {
        // An HMAC accepts a key of each length.
        let mut hmac = Hmac::<H>::new_from_slice(secret).expect("a key has no wrong length");
        hmac.update(message);
        hmac.finalize().into_bytes().to_vec()
    })
}
