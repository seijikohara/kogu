//! The methods of the signatures and the types of the keys in certificates.

use x509_parser::{
    prelude::{AlgorithmIdentifier, SubjectPublicKeyInfo},
    public_key::PublicKey as ParsedKey,
    signature_algorithm::RsaSsaPssParams,
};

use crate::keys::{Hash, Numbers, PublicKey, SHORTEST_RSA_KEY, Scheme};

/// The result of the comparison of a signature with a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    Valid,
    Wrong,
    /// The tool does not know the method or the type of the key.
    Unknown,
}

/// The method of a signature.
#[derive(Debug)]
pub struct Method {
    pub name: String,
    /// The broken hash function of the method.
    pub weak_hash: Option<&'static str>,
    scheme: Option<Scheme>,
}

const RSA_PSS: &str = "1.2.840.113549.1.1.10";

const fn ecdsa(hash: Hash) -> Option<Scheme> {
    let numbers = Numbers::Der;
    Some(Scheme::Ecdsa { hash, numbers })
}

/// Returns the method of an algorithm identifier.
pub fn method(algorithm: &AlgorithmIdentifier<'_>) -> Method {
    let id = algorithm.algorithm.to_id_string();
    if id == RSA_PSS {
        return rsa_pss(algorithm);
    }
    let rsa = |hash| Some(Scheme::RsaPkcs1(hash));
    let (name, weak_hash, scheme) = match id.as_str() {
        "1.2.840.113549.1.1.2" => ("RSA with MD2", Some("MD2"), None),
        "1.2.840.113549.1.1.4" => ("RSA with MD5", Some("MD5"), None),
        "1.2.840.113549.1.1.5" => ("RSA with SHA-1", Some("SHA-1"), rsa(Hash::Sha1)),
        "1.2.840.113549.1.1.14" => ("RSA with SHA-224", None, None),
        "1.2.840.113549.1.1.11" => ("RSA with SHA-256", None, rsa(Hash::Sha256)),
        "1.2.840.113549.1.1.12" => ("RSA with SHA-384", None, rsa(Hash::Sha384)),
        "1.2.840.113549.1.1.13" => ("RSA with SHA-512", None, rsa(Hash::Sha512)),
        "1.2.840.10045.4.1" => ("ECDSA with SHA-1", Some("SHA-1"), ecdsa(Hash::Sha1)),
        "1.2.840.10045.4.3.1" => ("ECDSA with SHA-224", None, None),
        "1.2.840.10045.4.3.2" => ("ECDSA with SHA-256", None, ecdsa(Hash::Sha256)),
        "1.2.840.10045.4.3.3" => ("ECDSA with SHA-384", None, ecdsa(Hash::Sha384)),
        "1.2.840.10045.4.3.4" => ("ECDSA with SHA-512", None, ecdsa(Hash::Sha512)),
        "1.2.840.10040.4.3" => ("DSA with SHA-1", Some("SHA-1"), None),
        "2.16.840.1.101.3.4.3.2" => ("DSA with SHA-256", None, None),
        "1.3.101.112" => ("Ed25519", None, Some(Scheme::Ed25519)),
        "1.3.101.113" => ("Ed448", None, None),
        "2.16.840.1.101.3.4.3.17" => ("ML-DSA-44", None, None),
        "2.16.840.1.101.3.4.3.18" => ("ML-DSA-65", None, None),
        "2.16.840.1.101.3.4.3.19" => ("ML-DSA-87", None, None),
        _ => {
            return Method {
                name: id,
                weak_hash: None,
                scheme: None,
            };
        }
    };
    Method {
        name: name.to_owned(),
        weak_hash,
        scheme,
    }
}

/// Reads the hash function and the length of the salt from the parameters.
fn rsa_pss(algorithm: &AlgorithmIdentifier<'_>) -> Method {
    let unknown = Method {
        name: "RSA-PSS".to_owned(),
        weak_hash: None,
        scheme: None,
    };
    let parameters = algorithm.parameters.as_ref();
    let Some(parameters) = parameters.and_then(|any| RsaSsaPssParams::try_from(any).ok()) else {
        return unknown;
    };
    let id = parameters.hash_algorithm_oid().to_id_string();
    let (name, hash) = match id.as_str() {
        "1.3.14.3.2.26" => ("SHA-1", Hash::Sha1),
        "2.16.840.1.101.3.4.2.1" => ("SHA-256", Hash::Sha256),
        "2.16.840.1.101.3.4.2.2" => ("SHA-384", Hash::Sha384),
        "2.16.840.1.101.3.4.2.3" => ("SHA-512", Hash::Sha512),
        _ => return unknown,
    };
    // The library needs the same hash function in both parts of the padding.
    let mask = parameters.mask_gen_algorithm();
    let has_one_hash = mask.is_ok_and(|mask| mask.hash.to_id_string() == id);
    let salt = usize::try_from(parameters.salt_length()).unwrap_or(usize::MAX);
    Method {
        name: format!("RSA-PSS with {name}"),
        weak_hash: (hash == Hash::Sha1).then_some("SHA-1"),
        scheme: has_one_hash.then_some(Scheme::RsaPss { hash, salt }),
    }
}

/// Compares a signature with a public key.
pub fn check(
    algorithm: &AlgorithmIdentifier<'_>,
    message: &[u8],
    signature: &[u8],
    key: &SubjectPublicKeyInfo<'_>,
) -> Check {
    let scheme = method(algorithm).scheme;
    let key = PublicKey::from_spki(key.raw);
    let Some((scheme, key)) = scheme.zip(key) else {
        return Check::Unknown;
    };
    // A key of another type cannot have created the signature.
    if key.verifies(scheme, message, signature).unwrap_or_default() {
        Check::Valid
    } else {
        Check::Wrong
    }
}

/// The type of a public key.
#[derive(Debug)]
pub struct KeyType {
    /// The name with the length, such as `RSA, 2048 bits`.
    pub name: String,
    /// The length of a key that is too short, in bits.
    pub short: Option<usize>,
}

/// Returns the type of a public key. The function also knows keys that the tool cannot use.
pub fn key_type(key: &SubjectPublicKeyInfo<'_>) -> KeyType {
    if let Ok(ParsedKey::RSA(key)) = key.parsed() {
        let bits = bits(key.modulus);
        return KeyType {
            name: format!("RSA, {bits} bits"),
            short: (bits < SHORTEST_RSA_KEY).then_some(bits),
        };
    }
    let id = key.algorithm.algorithm.to_id_string();
    let name = match id.as_str() {
        "1.2.840.10045.2.1" => {
            let curve = key.algorithm.parameters.as_ref();
            let curve = curve.and_then(|any| any.as_oid().ok());
            let curve = curve.map(|curve| curve.to_id_string());
            format!("Elliptic curve {}", curve_name(curve.as_deref()))
        }
        "1.2.840.113549.1.1.1" | RSA_PSS => "RSA".to_owned(),
        "1.2.840.10040.4.1" => "DSA".to_owned(),
        "1.3.101.110" => "X25519".to_owned(),
        "1.3.101.112" => "Ed25519".to_owned(),
        "1.3.101.113" => "Ed448".to_owned(),
        "2.16.840.1.101.3.4.3.17" => "ML-DSA-44".to_owned(),
        "2.16.840.1.101.3.4.3.18" => "ML-DSA-65".to_owned(),
        "2.16.840.1.101.3.4.3.19" => "ML-DSA-87".to_owned(),
        _ => id,
    };
    KeyType { name, short: None }
}

fn curve_name(id: Option<&str>) -> &str {
    match id {
        Some("1.2.840.10045.3.1.1") => "P-192",
        Some("1.3.132.0.33") => "P-224",
        Some("1.2.840.10045.3.1.7") => "P-256",
        Some("1.3.132.0.34") => "P-384",
        Some("1.3.132.0.35") => "P-521",
        Some("1.3.132.0.10") => "secp256k1",
        Some(id) => id,
        None => "with its own parameters",
    }
}

/// Returns the length of a number with the first byte at the start.
fn bits(number: &[u8]) -> usize {
    let zeros = number.iter().take_while(|byte| **byte == 0).count();
    let number = &number[zeros..];
    let first = number
        .first()
        .map_or(0, |byte| byte.leading_zeros() as usize);
    number.len() * 8 - first
}
