//! Finds public keys that have no frame of PEM.
//!
//! An attacker can sign a token with an HMAC and with the text of a public key as the
//! secret. The tool must therefore know each usual form of a public key.

use x509_parser::{
    prelude::{FromDer as _, SubjectPublicKeyInfo, X509Certificate},
    public_key::RSAPublicKey,
};

use crate::{
    bytes,
    keys::{Curve, PublicKey},
};

/// The starts of the types of OpenSSH keys. The types with `sk-` belong to security keys.
const SSH_TYPES: [&str; 3] = ["ssh-", "ecdsa-sha2-", "sk-"];
/// The start of the Base64 text of each OpenSSH key. The key starts with the length of its
/// type as a number of 4 bytes, so the first bytes are zero.
const SSH_START: &str = "AAAA";
/// The first line of the form that `ssh-keygen -e` writes.
const SSH2_START: &str = "---- BEGIN SSH2 PUBLIC KEY";

/// A public key, or `None` for a public key that the tool cannot use.
pub type Found = Option<PublicKey>;

/// Reads the DER form of a public key or of a certificate, or the binary form of an OpenSSH
/// key. `None` means that the bytes are something else.
pub fn from_bytes(content: &[u8]) -> Option<Found> {
    if let Ok((_, key)) = SubjectPublicKeyInfo::from_der(content) {
        return Some(PublicKey::from_spki(key.raw));
    }
    if let Ok((_, certificate)) = X509Certificate::from_der(content) {
        return Some(PublicKey::from_spki(certificate.public_key().raw));
    }
    if let Ok((rest, _)) = RSAPublicKey::from_der(content) {
        let key = &content[..content.len() - rest.len()];
        return Some(PublicKey::from_pkcs1(key));
    }
    from_ssh(content)
}

/// Reads the lines of the files `*.pub` and `authorized_keys`. The result is empty if the
/// text contains no line with a public key.
pub fn from_lines(text: &str) -> Vec<Found> {
    if text.starts_with(SSH2_START) {
        return vec![None];
    }
    let words = text.split_whitespace();
    let pairs = words.clone().zip(words.skip(1));
    pairs
        .filter(|(kind, key)| is_ssh_type(kind) && key.starts_with(SSH_START))
        .map(|(_, key)| from_ssh(&bytes::from_base64(key)?).flatten())
        .collect()
}

fn is_ssh_type(text: &str) -> bool {
    SSH_TYPES.iter().any(|start| text.starts_with(start))
}

/// Reads the fields of RFC 4253, 6.6, RFC 5656, 3.1, and RFC 8709, 4.
fn from_ssh(content: &[u8]) -> Option<Found> {
    let (kind, rest) = field(content)?;
    let kind = std::str::from_utf8(kind).ok()?;
    is_ssh_type(kind).then(|| ssh_key(kind, rest))
}

fn ssh_key(kind: &str, content: &[u8]) -> Found {
    let (first, rest) = field(content)?;
    let curve = match kind {
        "ssh-rsa" => {
            let (modulus, _) = field(rest)?;
            return PublicKey::from_rsa_numbers(modulus, first);
        }
        "ssh-ed25519" | "sk-ssh-ed25519@openssh.com" => return PublicKey::from_ed25519(first),
        "ecdsa-sha2-nistp256" | "sk-ecdsa-sha2-nistp256@openssh.com" => Curve::P256,
        "ecdsa-sha2-nistp384" => Curve::P384,
        "ecdsa-sha2-nistp521" => Curve::P521,
        _ => return None,
    };
    let (point, _) = field(rest)?;
    PublicKey::from_point(curve, point)
}

/// Returns the first field and the rest. A field starts with its length in 4 bytes.
fn field(content: &[u8]) -> Option<(&[u8], &[u8])> {
    let (length, rest) = content.split_first_chunk()?;
    let length = usize::try_from(u32::from_be_bytes(*length)).ok()?;
    rest.split_at_checked(length)
}
