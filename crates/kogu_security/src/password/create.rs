//! Creates passwords, passphrases, and PINs from random values.

use kogu_tool::{Control, Input, Language, Meter, Problem, Report, Text, Tone};

use super::{PIN, WORDS};
use crate::random;

const LOWERCASE: &str = "abcdefghijklmnopqrstuvwxyz";
const UPPERCASE: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const DIGITS: &str = "0123456789";
/// The symbols of ASCII without quotation marks, the backtick, the backslash, and the
/// vertical bar. The first three can end or change a quoted text in a shell or in source
/// code. The vertical bar looks like a letter.
pub const SYMBOLS: &str = "!#$%&()*+,-./:;<=>?@[]^_{}~";
const SIMILAR: &str = "0O1lI";

/// The words of the app, one per line. The number of words is a power of two, so each word
/// adds a whole number of bits.
const WORD_LIST: &str = include_str!("words.txt");
const SEPARATOR: &str = "-";

/// The number of different values in two random bytes.
const VALUES: usize = 1 << 16;

/// The strength that needs no warning, in bits. With 10 billion attempts per second, an
/// attacker needs 29 years for half of the values.
const STRONG: f64 = 64.0;
/// The strength below which an attacker needs only minutes with the same speed, in bits.
const WEAK: f64 = 40.0;
/// The strength that fills the bar, in bits. More bits give no more security.
const FULL: f64 = 128.0;

/// Creates the passwords of the form.
///
/// # Errors
///
/// Returns a problem if macOS returns no random numbers, or if the user stops the tool.
pub fn create(input: &Input, control: &Control) -> Result<Report, Problem> {
    let recipe = Recipe::read(input);
    let mut passwords = Vec::new();
    for _ in 0..input.number("amount") {
        passwords.push(recipe.password(control)?);
    }
    let [one, several] = recipe.titles();
    let title = if passwords.len() == 1 { one } else { several };
    let bits = recipe.bits();
    let text = Text::new(title, passwords.join("\n"), Language::Plain, "passwords");
    let report = Report::new().with(text.secret()).with(meter(bits));
    Ok(match recipe.warning(bits) {
        Some(warning) => report.note(Tone::Caution, warning),
        None => report,
    })
}

/// How the tool creates a password.
enum Recipe {
    /// Characters of several types. Each type occurs at least once.
    Characters {
        types: Vec<Vec<char>>,
        length: usize,
    },
    Words(usize),
    Pin(usize),
}

impl Recipe {
    fn read(input: &Input) -> Self {
        // The form limits each number, so the conversion never fails.
        let number = |id| usize::try_from(input.number(id)).unwrap_or_default();
        match input.choice("form") {
            WORDS => Self::Words(number("words")),
            PIN => Self::Pin(number("digits")),
            _ => {
                let mut types = vec![LOWERCASE, UPPERCASE];
                if input.is_on("has_digits") {
                    types.push(DIGITS);
                }
                if input.is_on("has_symbols") {
                    types.push(SYMBOLS);
                }
                let avoids_similar = input.is_on("avoids_similar");
                let is_used = |c: &char| !(avoids_similar && SIMILAR.contains(*c));
                Self::Characters {
                    types: types
                        .into_iter()
                        .map(|characters| characters.chars().filter(is_used).collect())
                        .collect(),
                    length: number("length"),
                }
            }
        }
    }

    /// Returns the titles for one password and for several passwords.
    const fn titles(&self) -> [&'static str; 2] {
        match self {
            Self::Characters { .. } => ["Password", "Passwords"],
            Self::Words(_) => ["Passphrase", "Passphrases"],
            Self::Pin(_) => ["PIN", "PINs"],
        }
    }

    fn password(&self, control: &Control) -> Result<String, Problem> {
        match self {
            Self::Characters { types, length } => {
                let all = types.concat();
                // A new attempt keeps the same probability for each permitted password. A
                // replacement of single characters would not.
                loop {
                    control.check()?;
                    let password: String = pick(&all, *length)?.into_iter().collect();
                    if types.iter().all(|kind| password.contains(kind.as_slice())) {
                        return Ok(password);
                    }
                }
            }
            Self::Words(amount) => Ok(pick(&words(), *amount)?.join(SEPARATOR)),
            Self::Pin(length) => {
                let digits: Vec<_> = DIGITS.chars().collect();
                Ok(pick(&digits, *length)?.into_iter().collect())
            }
        }
    }

    /// Returns the binary logarithm of the number of possible passwords.
    fn bits(&self) -> f64 {
        let bits = |values: usize, length: usize| (values as f64).log2() * length as f64;
        match self {
            Self::Characters { types, length } => {
                let sizes: Vec<_> = types.iter().map(Vec::len).collect();
                count_with_all_types(&sizes, *length).log2()
            }
            Self::Words(amount) => bits(words().len(), *amount),
            Self::Pin(length) => bits(DIGITS.len(), *length),
        }
    }

    /// Returns the limits of a weak password.
    fn warning(&self, bits: f64) -> Option<&'static str> {
        match self {
            Self::Pin(_) => {
                Some("Use a PIN only for a device or a service that limits the attempts.")
            }
            _ if bits >= STRONG => None,
            Self::Characters { .. } => Some(
                "An attacker with a stolen hash can try all passwords of the length. Increase the length.",
            ),
            Self::Words(_) => Some(
                "An attacker with a stolen hash can try all passphrases of the length. Add more words.",
            ),
        }
    }
}

/// Returns the number of texts that contain each type of character at least once.
///
/// The function adds and subtracts the texts without some types (inclusion–exclusion
/// principle). The longest password has 10^250 values, which the type can represent.
fn count_with_all_types(sizes: &[usize], length: usize) -> f64 {
    let all: usize = sizes.iter().sum();
    let length = length as f64;
    (0..1_u32 << sizes.len())
        .map(|missing| {
            let is_missing = |index: &usize| missing >> index & 1 == 1;
            let indexes = (0..sizes.len()).filter(is_missing);
            let removed: usize = indexes.map(|index| sizes[index]).sum();
            let sign = if missing.count_ones().is_multiple_of(2) {
                1.0
            } else {
                -1.0
            };
            sign * ((all - removed) as f64).powf(length)
        })
        .sum()
}

fn meter(bits: f64) -> Meter {
    let tone = if bits >= STRONG {
        Tone::Good
    } else if bits >= WEAK {
        Tone::Caution
    } else {
        Tone::Bad
    };
    Meter {
        title: "Strength".to_owned(),
        share: (bits / FULL).min(1.0) as f32,
        // A higher number than the exact one would promise too much.
        value: format!("{} bits", bits.floor()),
        tone,
    }
}

/// Returns the words in their order.
pub fn words() -> Vec<&'static str> {
    WORD_LIST.lines().collect()
}

/// Returns random items. Each item has the same probability.
fn pick<T: Copy>(items: &[T], amount: usize) -> Result<Vec<T>, Problem> {
    let mut picked = Vec::with_capacity(amount);
    while picked.len() < amount {
        let mut bytes = [0; 2];
        random::fill(&mut bytes)?;
        let index = index(u16::from_ne_bytes(bytes), items.len());
        picked.extend(index.and_then(|index| items.get(index)));
    }
    Ok(picked)
}

/// Returns the position of an item for a random value, or `None` if the caller needs
/// another value.
///
/// The remainder of all values would prefer the first items. The function therefore uses
/// only as many values as a multiple of `amount`, which is from 1 to 65,536.
pub fn index(value: u16, amount: usize) -> Option<usize> {
    let value = usize::from(value);
    (value < VALUES - VALUES % amount).then_some(value % amount)
}
