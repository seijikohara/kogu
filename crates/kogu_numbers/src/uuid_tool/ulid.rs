//! The text form of ULID values.

/// The alphabet of Crockford without I, L, O, and U.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// The number of characters of a value.
const LENGTH: usize = 26;
/// The number of random bits after the time.
pub(super) const RANDOM_BITS: u32 = 80;

/// Returns the text of a value.
pub(super) fn write(value: u128) -> String {
    let characters = (0..LENGTH).rev().map(|index| {
        let digit = (value >> (index * 5)) & 31;
        // The mask keeps the digit below the length of the alphabet.
        char::from(ALPHABET[digit as usize])
    });
    characters.collect()
}

/// Returns the value of a text, or `None` for another text. Lowercase letters have the
/// same meaning.
pub(super) fn read(text: &str) -> Option<u128> {
    // The first character has only 3 bits, because 26 characters have 130 bits.
    if text.len() != LENGTH || !matches!(text.as_bytes()[0], b'0'..=b'7') {
        return None;
    }
    text.bytes().try_fold(0, |value, character| {
        let character = character.to_ascii_uppercase();
        let digit = ALPHABET.iter().position(|known| *known == character)?;
        Some(value << 5 | u128::try_from(digit).ok()?)
    })
}
