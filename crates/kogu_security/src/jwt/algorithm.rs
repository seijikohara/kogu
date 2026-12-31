//! The methods for the signature of a token.

use crate::keys::{Curve, Hash, KeyKind, Numbers, PublicKey, Scheme};

/// How a method calculates the signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// The sender and the receiver have the same secret.
    Hmac(Hash),
    RsaPkcs1(Hash),
    RsaPss(Hash),
    Ecdsa(Curve, Hash),
    EdDsa,
}

/// A method and its name in the header.
#[derive(Clone, Copy, Debug)]
pub struct Algorithm {
    pub id: &'static str,
    pub method: Method,
}

/// The methods of RFC 7518, RFC 8037, and RFC 9864 that the tool can check.
const ALL: &[Algorithm] = &[
    algorithm("HS256", Method::Hmac(Hash::Sha256)),
    algorithm("HS384", Method::Hmac(Hash::Sha384)),
    algorithm("HS512", Method::Hmac(Hash::Sha512)),
    algorithm("RS256", Method::RsaPkcs1(Hash::Sha256)),
    algorithm("RS384", Method::RsaPkcs1(Hash::Sha384)),
    algorithm("RS512", Method::RsaPkcs1(Hash::Sha512)),
    algorithm("PS256", Method::RsaPss(Hash::Sha256)),
    algorithm("PS384", Method::RsaPss(Hash::Sha384)),
    algorithm("PS512", Method::RsaPss(Hash::Sha512)),
    algorithm("ES256", Method::Ecdsa(Curve::P256, Hash::Sha256)),
    algorithm("ES384", Method::Ecdsa(Curve::P384, Hash::Sha384)),
    algorithm("ES512", Method::Ecdsa(Curve::P521, Hash::Sha512)),
    algorithm("EdDSA", Method::EdDsa),
    algorithm("Ed25519", Method::EdDsa),
];

const fn algorithm(id: &'static str, method: Method) -> Algorithm {
    Algorithm { id, method }
}

impl Algorithm {
    /// Returns the method with the name.
    pub fn from_id(id: &str) -> Option<Self> {
        ALL.iter().find(|algorithm| algorithm.id == id).copied()
    }

    /// Returns the method for a key pair, or `None` for a method with a shared secret.
    pub fn scheme(self) -> Option<Scheme> {
        match self.method {
            Method::Hmac(_) => None,
            Method::RsaPkcs1(hash) => Some(Scheme::RsaPkcs1(hash)),
            // RFC 7518, 3.5: the salt has the length of the hash.
            Method::RsaPss(hash) => Some(Scheme::RsaPss {
                hash,
                salt: hash.length(),
            }),
            Method::Ecdsa(_, hash) => Some(Scheme::Ecdsa {
                hash,
                numbers: Numbers::Fixed,
            }),
            Method::EdDsa => Some(Scheme::Ed25519),
        }
    }

    /// Returns whether the method can use the key.
    pub fn fits(self, key: &PublicKey) -> bool {
        match (self.method, key.kind()) {
            (Method::RsaPkcs1(_) | Method::RsaPss(_), KeyKind::Rsa(_))
            | (Method::EdDsa, KeyKind::Ed25519) => true,
            (Method::Ecdsa(curve, _), KeyKind::Ec(key)) => curve == key,
            _ => false,
        }
    }

    /// Returns the type of the key that the method needs, such as `an RSA key`.
    pub fn needs(self) -> &'static str {
        match self.method {
            Method::Hmac(_) => "a shared secret",
            Method::RsaPkcs1(_) | Method::RsaPss(_) => "an RSA key",
            Method::Ecdsa(Curve::P256, _) => "a key for the curve P-256",
            Method::Ecdsa(Curve::P384, _) => "a key for the curve P-384",
            Method::Ecdsa(Curve::P521, _) => "a key for the curve P-521",
            Method::EdDsa => "an Ed25519 key",
        }
    }
}
