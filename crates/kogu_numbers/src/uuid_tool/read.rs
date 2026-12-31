//! Reads identifiers.

use jiff::Timestamp;
use uuid::{Uuid, Variant};

use super::{create::NANO_ALPHABET, ulid};

/// The usual length of a Nano ID.
pub(super) const NANO_LENGTH: usize = 21;
/// The number of intervals of 100 nanoseconds from 15 October 1582 to 1 January 1970.
const GREGORIAN_START: i128 = 0x01B2_1DD2_1381_4000;
const NANOSECONDS_PER_TICK: i128 = 100;

/// An identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Identifier {
    Uuid(Uuid),
    Ulid(u128),
    /// A text with the usual length and with the characters of a Nano ID.
    Nano,
}

impl Identifier {
    /// Reads an identifier. Quotation marks and a comma around it have no meaning.
    pub(super) fn read(text: &str) -> Option<Self> {
        let text = text.trim_matches(|c: char| c.is_whitespace() || "\"',".contains(c));
        if let Ok(value) = Uuid::try_parse(text) {
            return Some(Self::Uuid(value));
        }
        if let Some(value) = ulid::read(text) {
            return Some(Self::Ulid(value));
        }
        let is_nano = text.len() == NANO_LENGTH
            && text
                .bytes()
                .all(|character| NANO_ALPHABET.contains(&character));
        is_nano.then_some(Self::Nano)
    }

    pub(super) fn kind(self) -> String {
        let Self::Uuid(value) = self else {
            return match self {
                Self::Ulid(_) => "ULID".to_owned(),
                _ => "Nano ID, or another random text".to_owned(),
            };
        };
        if value.is_nil() {
            "Nil UUID".to_owned()
        } else if value.is_max() {
            "Max UUID".to_owned()
        } else if value.get_variant() != Variant::RFC4122 {
            "UUID with another variant".to_owned()
        } else if self.has_known_version() {
            format!("UUID version {}", value.get_version_num())
        } else {
            format!("UUID with the unknown version {}", value.get_version_num())
        }
    }

    /// Returns whether RFC 9562 defines the version of the UUID.
    pub(super) fn has_known_version(self) -> bool {
        match self {
            Self::Uuid(value) => {
                value.get_variant() == Variant::RFC4122 && matches!(value.get_version_num(), 1..=8)
            }
            _ => false,
        }
    }

    pub(super) fn variant(self) -> Option<&'static str> {
        let Self::Uuid(value) = self else {
            return None;
        };
        if value.is_nil() || value.is_max() {
            return None;
        }
        Some(match value.get_variant() {
            Variant::NCS => "NCS",
            Variant::Microsoft => "Microsoft",
            Variant::Future => "Reserved",
            _ => "RFC 9562",
        })
    }

    /// Returns the time in the identifier.
    pub(super) fn time(self) -> Option<Timestamp> {
        let milliseconds = |value: u128| {
            let milliseconds = i64::try_from(value >> 80).ok()?;
            Timestamp::from_millisecond(milliseconds).ok()
        };
        match self {
            Self::Ulid(value) => milliseconds(value),
            Self::Uuid(value) if self.has_known_version() => match value.get_version_num() {
                7 => milliseconds(value.as_u128()),
                1 | 6 => {
                    let (ticks, _) = value.get_timestamp()?.to_gregorian();
                    let ticks = i128::from(ticks) - GREGORIAN_START;
                    Timestamp::from_nanosecond(ticks * NANOSECONDS_PER_TICK).ok()
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// Returns the clock sequence and the node of a UUID with version 1 or 6.
    pub(super) fn sequence(self) -> Option<(u16, [u8; 6])> {
        let Self::Uuid(value) = self else {
            return None;
        };
        if !self.has_known_version() || !matches!(value.get_version_num(), 1 | 6) {
            return None;
        }
        let (_, sequence) = value.get_timestamp()?.to_gregorian();
        Some((sequence, value.get_node_id()?))
    }
}
