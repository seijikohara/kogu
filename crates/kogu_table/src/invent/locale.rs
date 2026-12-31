//! Invented names, places, and sentences for each language.

use super::random::Random;

mod english;
mod french;
mod german;
mod japanese;
mod spanish;

/// The values of a language.
///
/// A name can have a second part after `|` with the letters for an email address, such
/// as `Zoé|zoe`. The mark `#` stands for a random digit.
pub(super) struct Locale {
    first_names: &'static [&'static str],
    last_names: &'static [&'static str],
    /// The complete name with `{first}` and `{last}`.
    full_name: &'static str,
    companies: &'static [&'static str],
    jobs: &'static [&'static str],
    streets: &'static [&'static str],
    /// The address with `{street}`, `{number}`, and `{block}`.
    address: &'static str,
    /// The name of each city and the form of its postal codes.
    cities: &'static [(&'static str, &'static str)],
    countries: &'static [&'static str],
    /// Numbers that no subscriber has.
    phones: &'static [&'static str],
    words: &'static [&'static str],
    /// The text between two words.
    space: &'static str,
    /// The first parts of a sentence.
    subjects: &'static [&'static str],
    /// The last parts of a sentence.
    actions: &'static [&'static str],
}

/// The highest number of a house.
const HOUSE_NUMBERS: i64 = 180;
/// The highest number of a block in a Japanese address.
const BLOCK_NUMBERS: i64 = 5;

impl Locale {
    /// Returns the language of a choice.
    pub fn of(id: &str) -> &'static Self {
        match id {
            "ja" => &japanese::LOCALE,
            "fr" => &french::LOCALE,
            "de" => &german::LOCALE,
            "es" => &spanish::LOCALE,
            _ => &english::LOCALE,
        }
    }

    /// Invents a person. All columns of a row describe the same person.
    pub fn person(&self, random: &mut Random) -> Person {
        Person {
            first: random.pick(self.first_names),
            last: random.pick(self.last_names),
            full_name: self.full_name,
        }
    }

    /// Selects a city and the form of its postal codes.
    pub fn city(&self, random: &mut Random) -> (&'static str, &'static str) {
        self.cities[random.index(self.cities.len())]
    }

    pub fn company(&self, random: &mut Random) -> String {
        random.pick(self.companies).to_owned()
    }

    pub fn job(&self, random: &mut Random) -> String {
        random.pick(self.jobs).to_owned()
    }

    pub fn country(&self, random: &mut Random) -> String {
        random.pick(self.countries).to_owned()
    }

    pub fn street(&self, random: &mut Random) -> String {
        let street = random.pick(self.streets);
        let number = random.between(1, HOUSE_NUMBERS).to_string();
        let block = random.between(1, BLOCK_NUMBERS).to_string();
        let address = self.address.replace("{number}", &number);
        address
            .replace("{block}", &block)
            .replace("{street}", street)
    }

    pub fn phone(&self, random: &mut Random) -> String {
        let form = random.pick(self.phones);
        random.digits(form)
    }

    pub fn words(&self, random: &mut Random, count: usize) -> String {
        let words: Vec<_> = (0..count).map(|_| random.pick(self.words)).collect();
        words.join(self.space)
    }

    pub fn sentence(&self, random: &mut Random) -> String {
        let (subject, action) = (random.pick(self.subjects), random.pick(self.actions));
        format!("{subject}{}{action}", self.space)
    }
}

/// An invented person.
pub(super) struct Person {
    first: &'static str,
    last: &'static str,
    full_name: &'static str,
}

impl Person {
    pub fn first_name(&self) -> &'static str {
        name(self.first)
    }

    pub fn last_name(&self) -> &'static str {
        name(self.last)
    }

    pub fn full_name(&self) -> String {
        self.full_name
            .replace("{first}", self.first_name())
            .replace("{last}", self.last_name())
    }

    /// Returns the start of an email address in ASCII, such as `zoe.martin`.
    pub fn login(&self) -> String {
        format!("{}.{}", letters(self.first), letters(self.last)).to_lowercase()
    }
}

fn name(entry: &str) -> &str {
    entry.split('|').next().unwrap_or(entry)
}

fn letters(entry: &str) -> &str {
    entry.split('|').next_back().unwrap_or(entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [&str; 5] = ["en", "ja", "fr", "de", "es"];

    #[test]
    fn each_name_has_letters_for_an_address() {
        for id in ALL {
            let locale = Locale::of(id);
            for entry in locale.first_names.iter().chain(locale.last_names) {
                let letters = letters(entry);
                assert!(!letters.is_empty(), "{entry}");
                assert!(
                    letters.bytes().all(|byte| byte.is_ascii_alphabetic()),
                    "{entry}"
                );
            }
        }
    }

    #[test]
    fn no_list_has_a_value_twice() {
        for id in ALL {
            let locale = Locale::of(id);
            for list in [
                locale.first_names,
                locale.last_names,
                locale.companies,
                locale.jobs,
                locale.streets,
                locale.countries,
                locale.words,
                locale.subjects,
                locale.actions,
            ] {
                let values: std::collections::HashSet<_> = list.iter().collect();
                assert_eq!(values.len(), list.len(), "{id}: {list:?}");
                assert!(list.len() >= 8, "{id}: {list:?}");
            }
        }
    }

    /// - The North American plan reserves 555-0100 to 555-0199 for fiction.
    /// - Arcep reserves six blocks for audiovisual works in France (decision 2018-0881).
    /// - The Bundesnetzagentur lists the "Drama Numbers" of Germany.
    /// - Japan and Spain have no block. A local number in Japan and a number in Spain
    ///   never start with a zero, so nobody can have the numbers.
    #[test]
    fn no_subscriber_has_a_phone_number() {
        let starts: [(&str, &[&str]); 5] = [
            (
                "en",
                &[
                    "(202) 555-01",
                    "(312) 555-01",
                    "(415) 555-01",
                    "(617) 555-01",
                ],
            ),
            ("ja", &["03-0", "06-0", "011-0", "092-0"]),
            (
                "fr",
                &[
                    "01 99 00 ",
                    "02 61 91 ",
                    "03 53 01 ",
                    "04 65 71 ",
                    "05 36 49 ",
                    "06 39 98 ",
                ],
            ),
            (
                "de",
                &[
                    "030 23125",
                    "069 90009",
                    "040 66969",
                    "0221 4710",
                    "089 99998",
                ],
            ),
            ("es", &["000 "]),
        ];
        for (id, starts) in starts {
            for row in 0..200 {
                let phone = Locale::of(id).phone(&mut Random::new("a", row, 0));
                assert!(
                    starts.iter().any(|start| phone.starts_with(start)),
                    "{phone}"
                );
            }
        }
    }
}
