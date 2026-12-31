//! The methods, and the calculation in small steps.

use hmac::{KeyInit as _, Mac, SimpleHmac};
use sha2::Digest;

/// A method that calculates a hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Md5,
    Sha1,
    Sha256,
    Sha384,
    Sha512,
    Sha3_256,
    Sha3_512,
    Blake3,
    Crc32,
}

impl Method {
    /// All methods in the order of the result.
    pub const ALL: [Self; 9] = [
        Self::Md5,
        Self::Sha1,
        Self::Sha256,
        Self::Sha384,
        Self::Sha512,
        Self::Sha3_256,
        Self::Sha3_512,
        Self::Blake3,
        Self::Crc32,
    ];

    /// The identifier in the form.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Md5 => "md5",
            Self::Sha1 => "sha1",
            Self::Sha256 => "sha256",
            Self::Sha384 => "sha384",
            Self::Sha512 => "sha512",
            Self::Sha3_256 => "sha3-256",
            Self::Sha3_512 => "sha3-512",
            Self::Blake3 => "blake3",
            Self::Crc32 => "crc32",
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Md5 => "MD5",
            Self::Sha1 => "SHA-1",
            Self::Sha256 => "SHA-256",
            Self::Sha384 => "SHA-384",
            Self::Sha512 => "SHA-512",
            Self::Sha3_256 => "SHA3-256",
            Self::Sha3_512 => "SHA3-512",
            Self::Blake3 => "BLAKE3",
            Self::Crc32 => "CRC32",
        }
    }

    /// The number of hexadecimal digits.
    pub const fn digits(self) -> usize {
        match self {
            Self::Crc32 => 8,
            Self::Md5 => 32,
            Self::Sha1 => 40,
            Self::Sha256 | Self::Sha3_256 | Self::Blake3 => 64,
            Self::Sha384 => 96,
            Self::Sha512 | Self::Sha3_512 => 128,
        }
    }

    /// Why the method does not protect against a deliberate change. Empty for a secure
    /// method.
    pub const fn weakness(self) -> &'static str {
        match self {
            Self::Md5 | Self::Sha1 => {
                "Not secure. An attacker can create two files with the same hash."
            }
            Self::Crc32 => "Not secure. The value finds only accidental changes.",
            _ => "",
        }
    }

    /// Reads a name from a checksum file, such as `SHA256`, `SHA2-256`, or `sha256`.
    pub fn from_name(name: &str) -> Option<Self> {
        let name = name.trim().to_ascii_lowercase().replace('_', "-");
        let name = name.strip_prefix("hmac-").unwrap_or(&name);
        let name = name.replace("sha2-", "sha").replace("sha-", "sha");
        Self::ALL.into_iter().find(|method| method.id() == name)
    }

    /// Returns the methods with a number of hexadecimal digits.
    pub fn with_digits(digits: usize) -> Vec<Self> {
        let methods = Self::ALL.into_iter();
        methods.filter(|method| method.digits() == digits).collect()
    }

    /// Starts the calculation. With a key, the result is an HMAC. `None` means that the
    /// method has no HMAC.
    pub fn start(self, key: &[u8]) -> Option<Box<dyn Hasher>> {
        /// Starts a method, or its HMAC.
        macro_rules! start {
            ($hash:ty) => {
                if key.is_empty() {
                    Box::new(Plain(<$hash>::new()))
                } else {
                    Box::new(Keyed(SimpleHmac::<$hash>::new_from_slice(key).ok()?))
                }
            };
        }
        Some(match self {
            Self::Md5 => start!(md5::Md5),
            Self::Sha1 => start!(sha1::Sha1),
            Self::Sha256 => start!(sha2::Sha256),
            Self::Sha384 => start!(sha2::Sha384),
            Self::Sha512 => start!(sha2::Sha512),
            Self::Sha3_256 => start!(sha3::Sha3_256),
            Self::Sha3_512 => start!(sha3::Sha3_512),
            Self::Blake3 if key.is_empty() => Box::new(blake3::Hasher::new()),
            Self::Crc32 if key.is_empty() => Box::new(crc32fast::Hasher::new()),
            Self::Blake3 | Self::Crc32 => return None,
        })
    }
}

/// Returns the names as a part of a sentence, such as `MD5, SHA-1, and SHA-256`.
pub fn list(methods: &[Method], conjunction: &str) -> String {
    let names: Vec<_> = methods.iter().map(|method| method.name()).collect();
    match names.as_slice() {
        [] => String::new(),
        [name] => (*name).to_owned(),
        [first, second] => format!("{first} {conjunction} {second}"),
        [first @ .., last] => format!("{}, {conjunction} {last}", first.join(", ")),
    }
}

/// A calculation that receives its data in parts.
pub trait Hasher: Send {
    fn update(&mut self, part: &[u8]);
    /// Returns the bytes of the hash.
    fn finish(self: Box<Self>) -> Vec<u8>;
}

struct Plain<D>(D);

impl<D: Digest + Send> Hasher for Plain<D> {
    fn update(&mut self, part: &[u8]) {
        self.0.update(part);
    }

    fn finish(self: Box<Self>) -> Vec<u8> {
        self.0.finalize().to_vec()
    }
}

struct Keyed<M>(M);

impl<M: Mac + Send> Hasher for Keyed<M> {
    fn update(&mut self, part: &[u8]) {
        self.0.update(part);
    }

    fn finish(self: Box<Self>) -> Vec<u8> {
        self.0.finalize().into_bytes().to_vec()
    }
}

impl Hasher for blake3::Hasher {
    fn update(&mut self, part: &[u8]) {
        Self::update(self, part);
    }

    fn finish(self: Box<Self>) -> Vec<u8> {
        self.finalize().as_bytes().to_vec()
    }
}

impl Hasher for crc32fast::Hasher {
    fn update(&mut self, part: &[u8]) {
        Self::update(self, part);
    }

    fn finish(self: Box<Self>) -> Vec<u8> {
        self.finalize().to_be_bytes().to_vec()
    }
}
