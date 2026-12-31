//! Random numbers that stay the same for a seed in each version of the app.

use std::hash::{BuildHasher as _, Hasher as _, RandomState};

/// The first number after the last seed that the tool selects. A person can type nine
/// digits again.
const NEW_SEEDS: u64 = 1_000_000_000;

/// The generator SplitMix64. The numbers are not suitable for secrets.
#[derive(Clone, Debug)]
pub(super) struct Random(u64);

impl Random {
    /// Creates a generator for one value. A value depends only on the seed, on the row,
    /// and on the stream, so another column does not change it.
    pub fn new(seed: &str, row: usize, stream: usize) -> Self {
        let mut random = Self(hash(seed));
        for part in [row, stream] {
            random.0 ^= part as u64;
            random.0 = random.next();
        }
        random
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^ (mixed >> 31)
    }

    /// Returns 128 random bits.
    pub fn bits(&mut self) -> u128 {
        u128::from(self.next()) << 64 | u128::from(self.next())
    }

    /// Returns a number below the limit, or zero for the limit zero.
    pub fn below(&mut self, limit: u64) -> u64 {
        // The upper half of the product is below the limit, so the cast keeps the value.
        ((u128::from(self.next()) * u128::from(limit)) >> 64) as u64
    }

    /// Returns a number from `low` to `high`. The numbers must have this order.
    pub fn between(&mut self, low: i64, high: i64) -> i64 {
        let amount = high.abs_diff(low);
        let offset = match amount.checked_add(1) {
            Some(limit) => self.below(limit),
            None => self.next(),
        };
        low.wrapping_add_unsigned(offset)
    }

    /// Returns one of the values. The list must not be empty.
    pub fn pick<'a, T: ?Sized>(&mut self, values: &[&'a T]) -> &'a T {
        values[self.index(values.len())]
    }

    /// Returns a position in a list with the length.
    pub fn index(&mut self, length: usize) -> usize {
        // The result is below a length that has the type `usize`.
        self.below(length as u64) as usize
    }

    /// Replaces each `#` with a digit.
    pub fn digits(&mut self, pattern: &str) -> String {
        let characters = pattern.chars().map(|character| match character {
            '#' => char::from_digit(self.below(10) as u32, 10).unwrap_or('0'),
            _ => character,
        });
        characters.collect()
    }
}

/// Selects a seed for a run without one.
pub(super) fn new_seed() -> String {
    // The standard library gets the keys of the hasher from the random numbers of macOS.
    (RandomState::new().build_hasher().finish() % NEW_SEEDS).to_string()
}

/// The hash FNV-1a with 64 bits.
fn hash(text: &str) -> u64 {
    text.bytes().fold(0xCBF2_9CE4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01B3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The numbers for the seed 1234567 are in the task "Pseudo-random numbers/Splitmix64"
    /// of Rosetta Code.
    #[test]
    fn the_generator_is_split_mix() {
        let mut random = Random(1_234_567);
        let expected = [
            6_457_827_717_110_365_317,
            3_203_168_211_198_807_973,
            9_817_491_932_198_370_423,
        ];
        assert_eq!([random.next(), random.next(), random.next()], expected);
    }

    /// The hashes are in the test vectors of the draft `draft-eastlake-fnv`.
    #[test]
    fn the_hash_is_fnv() {
        assert_eq!(hash(""), 0xCBF2_9CE4_8422_2325);
        assert_eq!(hash("a"), 0xAF63_DC4C_8601_EC8C);
        assert_eq!(hash("foobar"), 0x8594_4171_F739_67E8);
    }

    #[test]
    fn a_number_is_inside_the_range() {
        let mut random = Random::new("a", 0, 0);
        let numbers: Vec<_> = (0..1000).map(|_| random.between(-2, 2)).collect();
        for number in -2..=2 {
            assert!(numbers.contains(&number), "{number}");
        }
        assert!(numbers.iter().all(|number| (-2..=2).contains(number)));
        assert_eq!(random.between(7, 7), 7);
        assert_eq!(random.below(0), 0);
        random.between(i64::MIN, i64::MAX);
        let digits = random.digits("0#-#");
        assert!(digits.starts_with('0') && digits.len() == 4 && !digits.contains('#'));
    }

    #[test]
    fn a_new_seed_has_digits() {
        let seed = new_seed();
        assert!((1..=9).contains(&seed.len()));
        assert!(seed.bytes().all(|byte| byte.is_ascii_digit()));
    }
}
