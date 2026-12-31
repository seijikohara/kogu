//! Creates identifiers.

use kogu_tool::{Choice, Control, Problem};
use uuid::{ContextV1, ContextV7, Timestamp, Uuid};

use super::ulid;

pub(super) const V7: &str = "v7";
pub(super) const V4: &str = "v4";
pub(super) const V1: &str = "v1";
pub(super) const V5: &str = "v5";
pub(super) const ULID: &str = "ulid";
pub(super) const NANO: &str = "nano";
pub(super) const KINDS: &[Choice] = &[
    Choice::new(V7, "UUID version 7"),
    Choice::new(V4, "UUID version 4"),
    Choice::new(V1, "UUID version 1"),
    Choice::new(V5, "UUID version 5"),
    Choice::new(ULID, "ULID"),
    Choice::new(NANO, "Nano ID"),
];

const UPPER: &str = "upper";
const SIMPLE: &str = "simple";
const BRACED: &str = "braced";
pub(super) const FORMS: &[Choice] = &[
    Choice::new("lower", "Lowercase"),
    Choice::new(UPPER, "Uppercase"),
    Choice::new(SIMPLE, "Without hyphens"),
    Choice::new(BRACED, "With braces"),
];

pub(super) const NAMESPACES: &[&str] = &["DNS", "URL", "OID", "X.500"];

/// The characters of a Nano ID. The number of characters is a power of 2, so each random
/// byte selects one without a preference.
pub(super) const NANO_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_-";
/// The bit that marks an address as an address without a network card.
const MULTICAST: u8 = 1;
/// The number of values between two checks for a cancellation.
const CHECK_INTERVAL: usize = 100;

/// Creates identifiers with a time or with random bits.
///
/// # Errors
///
/// Returns a problem if macOS returns no random bytes, or if the user canceled the tool.
pub(super) fn values(
    kind: &str,
    amount: usize,
    length: usize,
    form: &str,
    now: jiff::Timestamp,
    control: &Control,
) -> Result<Vec<String>, Problem> {
    let second = u64::try_from(now.as_second()).unwrap_or_default();
    let nanosecond = u32::try_from(now.subsec_nanosecond()).unwrap_or_default();
    let millisecond = u128::try_from(now.as_millisecond()).unwrap_or_default();
    let context = ContextV1::new_random();
    let ordered_context = ContextV7::new();
    // The real address of the Mac would identify the Mac in each value.
    let mut node: [u8; 6] = random()?;
    node[0] |= MULTICAST;
    let start = random::<10>()?;
    let start = start
        .iter()
        .fold(0, |value, byte| value << 8 | u128::from(*byte));
    // Each ULID is one larger than the last one. The highest bit stays free for the sum.
    let mut next_ulid = millisecond << ulid::RANDOM_BITS | start >> 1;

    let mut values = Vec::with_capacity(amount);
    for index in 0..amount {
        if index % CHECK_INTERVAL == 0 {
            control.check()?;
        }
        values.push(match kind {
            NANO => nano(length)?,
            ULID => {
                let value = ulid::write(next_ulid);
                next_ulid += 1;
                value
            }
            V4 => write(Uuid::new_v4(), form),
            V1 => {
                let time = Timestamp::from_unix(&context, second, nanosecond);
                write(Uuid::new_v1(time, &node), form)
            }
            _ => {
                let time = Timestamp::from_unix(&ordered_context, second, nanosecond);
                write(Uuid::new_v7(time), form)
            }
        });
    }
    Ok(values)
}

fn random<const N: usize>() -> Result<[u8; N], Problem> {
    let mut bytes = [0; N];
    fill(&mut bytes)?;
    Ok(bytes)
}

fn fill(bytes: &mut [u8]) -> Result<(), Problem> {
    getrandom::fill(bytes).map_err(|_| Problem::new("macOS returned no random bytes."))
}

fn nano(length: usize) -> Result<String, Problem> {
    let mut bytes = vec![0; length];
    fill(&mut bytes)?;
    let characters = bytes
        .iter()
        .map(|byte| char::from(NANO_ALPHABET[usize::from(byte % 64)]));
    Ok(characters.collect())
}

/// Returns the text of a value in a form.
pub(super) fn write(value: Uuid, form: &str) -> String {
    match form {
        UPPER => format!("{:X}", value.hyphenated()),
        SIMPLE => value.simple().to_string(),
        BRACED => value.braced().to_string(),
        _ => value.hyphenated().to_string(),
    }
}

/// Creates the identifier of a name.
///
/// # Errors
///
/// Returns a problem if the namespace is no known name and no UUID.
pub(super) fn named(namespace: &str, name: &str) -> Result<Uuid, Problem> {
    let namespace = namespace.trim();
    let known = match namespace.to_ascii_uppercase().as_str() {
        "" | "DNS" => Some(Uuid::NAMESPACE_DNS),
        "URL" => Some(Uuid::NAMESPACE_URL),
        "OID" => Some(Uuid::NAMESPACE_OID),
        "X.500" | "X500" => Some(Uuid::NAMESPACE_X500),
        _ => Uuid::try_parse(namespace).ok(),
    };
    let unknown = || {
        Problem::new(format!("The namespace {namespace} is not a UUID."))
            .hint("Type DNS, URL, OID, X.500, or a UUID.")
            .in_field("namespace")
    };
    let namespace = known.ok_or_else(unknown)?;
    Ok(Uuid::new_v5(&namespace, name.as_bytes()))
}
