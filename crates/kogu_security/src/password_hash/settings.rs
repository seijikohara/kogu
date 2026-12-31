//! The algorithms and their settings.

use kogu_tool::{Control, Fact, Problem, format};

use super::pbkdf2;

const KIB: u64 = 1024;
const MIB: u64 = 1024 * KIB;
/// The most memory that a calculation can use, in bytes. The recommendations need 128 MiB
/// at most.
const MEMORY_LIMIT: u64 = 1024 * MIB;
/// The most memory that a calculation can write in all passes, in bytes. The libraries
/// cannot stop, so the limit keeps the time below 30 seconds. An Apple M2 Pro calculates
/// scrypt with the limit in 22 seconds, and Argon2 in 6 seconds.
const WORK_LIMIT: u64 = 10 * MEMORY_LIMIT;
/// The highest cost of bcrypt. An Apple M2 Pro needs 15 seconds for it, and each step
/// doubles the time.
const BCRYPT_LIMIT: u32 = 18;
/// The most iterations of PBKDF2 in all blocks of a hash. An Apple M2 Pro needs 19 seconds
/// for SHA-256 and 27 seconds for SHA-512 in a build for the development.
const PBKDF2_SHA256_LIMIT: u32 = 10_000_000;
const PBKDF2_SHA512_LIMIT: u32 = 8_000_000;

/// The number of bytes of a password that bcrypt uses.
pub const BCRYPT_BYTES: usize = 72;

/// The hash function of PBKDF2.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pbkdf2Hash {
    Sha256,
    Sha512,
}

/// An algorithm with its settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Settings {
    Argon2 {
        algorithm: argon2::Algorithm,
        version: argon2::Version,
        /// In KiB.
        memory: u32,
        passes: u32,
        lanes: u32,
    },
    Bcrypt {
        /// The version, such as `2b`.
        version: String,
        cost: u32,
    },
    Scrypt {
        /// The binary logarithm of the parameter N.
        log_n: u32,
        r: u32,
        p: u32,
    },
    Pbkdf2 {
        hash: Pbkdf2Hash,
        iterations: u32,
    },
}

impl Pbkdf2Hash {
    /// Returns the length of a block in bytes, and the most iterations in all blocks.
    const fn limits(self) -> (usize, u32) {
        match self {
            Self::Sha256 => (32, PBKDF2_SHA256_LIMIT),
            Self::Sha512 => (64, PBKDF2_SHA512_LIMIT),
        }
    }
}

impl Settings {
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Argon2 { algorithm, .. } => match algorithm {
                argon2::Algorithm::Argon2d => "Argon2d",
                argon2::Algorithm::Argon2i => "Argon2i",
                argon2::Algorithm::Argon2id => "Argon2id",
            },
            Self::Bcrypt { .. } => "bcrypt",
            Self::Scrypt { .. } => "scrypt",
            Self::Pbkdf2 { .. } => "PBKDF2",
        }
    }

    /// Returns the values that the user knows from other programs.
    pub fn facts(&self) -> Vec<Fact> {
        let number = |number: u32| format::number(u64::from(number));
        match self {
            Self::Argon2 {
                version,
                memory,
                passes,
                lanes,
                ..
            } => {
                let version = match version {
                    argon2::Version::V0x10 => "1.0",
                    argon2::Version::V0x13 => "1.3",
                };
                vec![
                    Fact::new("Algorithm", format!("{}, version {version}", self.name())),
                    Fact::new("Memory", memory_text(u64::from(*memory) * KIB)),
                    Fact::new("Passes", number(*passes)),
                    Fact::new("Parallelism", number(*lanes)),
                ]
            }
            Self::Bcrypt { version, cost } => vec![
                Fact::new("Algorithm", format!("bcrypt, version {version}")),
                Fact::new("Cost", number(*cost)),
            ],
            Self::Scrypt { log_n, r, p } => vec![
                Fact::new("Algorithm", "scrypt"),
                Fact::new("Cost (N)", format!("2^{log_n}")),
                Fact::new("Block size (r)", number(*r)),
                Fact::new("Parallelism (p)", number(*p)),
                Fact::new("Memory", memory_text(scrypt_memory(*log_n, *r))),
            ],
            Self::Pbkdf2 { hash, iterations } => {
                let hash = match hash {
                    Pbkdf2Hash::Sha256 => "SHA-256",
                    Pbkdf2Hash::Sha512 => "SHA-512",
                };
                vec![
                    Fact::new("Algorithm", format!("PBKDF2 with HMAC-{hash}")),
                    Fact::new("Iterations", number(*iterations)),
                ]
            }
        }
    }

    /// Returns why the settings are too weak for new passwords.
    ///
    /// The values come from the Password Storage Cheat Sheet of OWASP, as of 2026:
    /// <https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html>
    pub fn weakness(&self) -> Option<String> {
        /// The memory in KiB, and the passes that it needs at least.
        const ARGON2: [(u32, u32); 5] = [
            (47_104, 1),
            (19_456, 2),
            (12_288, 3),
            (9_216, 4),
            (7_168, 5),
        ];
        /// The logarithm of N, and the parallelism that it needs at least.
        const SCRYPT: [(u32, u32); 5] = [(17, 1), (16, 2), (15, 3), (14, 5), (13, 10)];
        const SCRYPT_BLOCK: u32 = 8;
        const BCRYPT_COST: u32 = 10;
        const SHA256_ITERATIONS: u32 = 600_000;
        const SHA512_ITERATIONS: u32 = 220_000;

        let (is_strong, minimum) = match self {
            Self::Argon2 { memory, passes, .. } => (
                ARGON2
                    .iter()
                    .any(|(least, rounds)| memory >= least && passes >= rounds),
                "19 MiB of memory with 2 passes".to_owned(),
            ),
            Self::Bcrypt { cost, .. } => (*cost >= BCRYPT_COST, format!("a cost of {BCRYPT_COST}")),
            Self::Scrypt { log_n, r, p } => (
                *r >= SCRYPT_BLOCK
                    && SCRYPT
                        .iter()
                        .any(|(least, lanes)| log_n >= least && p >= lanes),
                "a cost of 2^17 with a block size of 8".to_owned(),
            ),
            Self::Pbkdf2 { hash, iterations } => {
                let least = match hash {
                    Pbkdf2Hash::Sha256 => SHA256_ITERATIONS,
                    Pbkdf2Hash::Sha512 => SHA512_ITERATIONS,
                };
                let text = format!("{} iterations", format::number(u64::from(least)));
                (*iterations >= least, text)
            }
        };
        (!is_strong).then(|| {
            format!("The settings are too weak for new passwords. OWASP recommends {minimum}.")
        })
    }

    /// Checks that the calculation of a hash with `length` bytes ends in 30 seconds.
    ///
    /// # Errors
    ///
    /// Returns a problem if the calculation needs too much memory or time.
    pub fn check_size(&self, length: usize) -> Result<(), Problem> {
        let too_high = |name: &str, limit: String| {
            Err(Problem::new(format!("The {name} of the hash is too high."))
                .hint(format!("The tool calculates hashes with up to {limit}.")))
        };
        let (memory, rounds) = match self {
            Self::Argon2 { memory, passes, .. } => (u64::from(*memory) * KIB, *passes),
            Self::Scrypt { log_n, r, p } => {
                // The library also keeps one block for each lane.
                let lanes = scrypt_memory(0, *r).saturating_mul(u64::from(*p));
                if scrypt_memory(*log_n, *r).saturating_add(lanes) > MEMORY_LIMIT {
                    return too_high("memory", memory_text(MEMORY_LIMIT));
                }
                (scrypt_memory(*log_n, *r), *p)
            }
            Self::Bcrypt { cost, .. } if *cost > BCRYPT_LIMIT => {
                return too_high("cost", format!("a cost of {BCRYPT_LIMIT}"));
            }
            Self::Pbkdf2 { hash, iterations } => {
                let (block, limit) = hash.limits();
                let blocks = length.div_ceil(block).max(1) as u64;
                let limit = u64::from(limit) / blocks;
                if u64::from(*iterations) <= limit {
                    return Ok(());
                }
                let text = Problem::new("The number of iterations of the hash is too high.");
                return Err(text.hint(format!(
                    "The tool calculates a hash with {} with up to {} iterations.",
                    format::count(length, "byte"),
                    format::number(limit)
                )));
            }
            Self::Bcrypt { .. } => return Ok(()),
        };
        if memory > MEMORY_LIMIT {
            too_high("memory", memory_text(MEMORY_LIMIT))
        } else if memory.saturating_mul(u64::from(rounds)) > WORK_LIMIT {
            let limit = memory_text(WORK_LIMIT);
            too_high("amount of work", format!("{limit} of memory in all passes"))
        } else {
            Ok(())
        }
    }

    /// Calculates the bytes of the hash. The function is not for bcrypt, because its
    /// library works with texts.
    ///
    /// Only PBKDF2 can stop during the calculation. The other libraries have no way to
    /// stop.
    ///
    /// # Errors
    ///
    /// Returns a problem if the settings are not valid, or if the user cancels the tool.
    pub fn calculate(
        &self,
        password: &[u8],
        salt: &[u8],
        length: usize,
        control: &Control,
    ) -> Result<Vec<u8>, Problem> {
        let mut hash = vec![0; length];
        let result = match self {
            Self::Argon2 {
                algorithm,
                version,
                memory,
                passes,
                lanes,
            } => argon2::Params::new(*memory, *passes, *lanes, Some(length))
                .and_then(|params| {
                    let argon2 = argon2::Argon2::new(*algorithm, *version, params);
                    argon2.hash_password_into(password, salt, &mut hash)
                })
                .ok(),
            Self::Bcrypt { .. } => None,
            Self::Scrypt { log_n, r, p } => u8::try_from(*log_n)
                .ok()
                .and_then(|log_n| scrypt::Params::new(log_n, *r, *p).ok())
                .and_then(|params| scrypt::scrypt(password, salt, &params, &mut hash).ok()),
            Self::Pbkdf2 {
                hash: kind,
                iterations,
            } => {
                return pbkdf2::calculate(*kind, password, salt, *iterations, length, control);
            }
        };
        result.map(|()| hash).ok_or_else(not_valid)
    }
}

/// The problem of settings that no program can use.
pub fn not_valid() -> Problem {
    Problem::new("The settings of the hash are not valid.").hint("Copy the complete hash again.")
}

/// Returns the memory of scrypt in bytes. A block has 128 bytes.
fn scrypt_memory(log_n: u32, r: u32) -> u64 {
    let n = 1_u64.checked_shl(log_n).unwrap_or(u64::MAX);
    n.saturating_mul(u64::from(r)).saturating_mul(128)
}

fn memory_text(bytes: u64) -> String {
    if bytes < KIB {
        format!("{bytes} bytes")
    } else if bytes < MIB || !bytes.is_multiple_of(MIB) {
        format!("{} KiB", format::number(bytes / KIB))
    } else {
        format!("{} MiB", format::number(bytes / MIB))
    }
}
