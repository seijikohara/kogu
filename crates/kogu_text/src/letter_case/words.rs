//! The words in a name, and the forms that join them.

use unicode_normalization::char::is_combining_mark;

/// The type of a character for the division of a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    Upper,
    /// A lowercase letter, or a letter without a case, such as a kanji.
    Letter,
    Digit,
    /// A character that belongs to the character before it.
    Mark,
    /// An apostrophe, as in `don't`.
    Apostrophe,
    Separator,
}

fn class(character: char) -> Class {
    match character {
        '\'' | '\u{2019}' => Class::Apostrophe,
        _ if character.is_uppercase() => Class::Upper,
        _ if character.is_numeric() => Class::Digit,
        _ if character.is_alphabetic() => Class::Letter,
        _ if is_combining_mark(character) => Class::Mark,
        _ => Class::Separator,
    }
}

/// Divides a name into its words.
///
/// The ends of the words are spaces, signs, and changes of the case. `HTTPServer` has the
/// words `HTTP` and `Server`. A digit belongs to the word before it.
pub fn split(text: &str) -> Vec<String> {
    let characters: Vec<_> = text
        .chars()
        .map(|character| (character, class(character)))
        .collect();
    let mut words = Vec::new();
    let mut word = String::new();
    let mut previous = Class::Separator;
    for (index, (character, class)) in characters.iter().enumerate() {
        let is_start = match class {
            Class::Mark => {
                word.push(*character);
                continue;
            }
            Class::Apostrophe if !word.is_empty() => continue,
            Class::Separator | Class::Apostrophe => {
                finish(&mut words, &mut word);
                previous = Class::Separator;
                continue;
            }
            Class::Upper => {
                previous != Class::Upper || is_last_of_uppercase(&characters[index + 1..])
            }
            Class::Letter | Class::Digit => false,
        };
        if is_start {
            finish(&mut words, &mut word);
        }
        word.push(*character);
        previous = *class;
    }
    finish(&mut words, &mut word);
    words
}

fn finish(words: &mut Vec<String>, word: &mut String) {
    if !word.is_empty() {
        words.push(std::mem::take(word));
    }
}

/// Returns whether an uppercase letter after another one starts a new word. The function
/// gets the characters after the letter. The `s` in `URLs` starts no word.
fn is_last_of_uppercase(rest: &[(char, Class)]) -> bool {
    let mut rest = rest.iter().filter(|(_, class)| *class != Class::Mark);
    let (first, second) = (rest.next(), rest.next());
    match first {
        Some(('s', _)) => matches!(second, Some((_, Class::Letter))),
        Some((_, Class::Letter)) => true,
        _ => false,
    }
}

/// Changes the first character to uppercase, and all others to lowercase.
pub fn capitalize(word: &str) -> String {
    let mut characters = word.chars();
    let Some(first) = characters.next() else {
        return String::new();
    };
    let mut result: String = first.to_uppercase().collect();
    // The German sharp s becomes two letters.
    if result.chars().nth(1).is_some_and(char::is_alphabetic) {
        result = capitalize_start(&result);
    }
    result.push_str(&characters.as_str().to_lowercase());
    result
}

fn capitalize_start(letters: &str) -> String {
    let mut characters = letters.chars();
    let first = characters.next().into_iter();
    first
        .chain(characters.flat_map(char::to_lowercase))
        .collect()
}

/// Joins the words of a name with a separator after a change of each word.
pub fn join(text: &str, separator: &str, change: impl Fn(usize, &str) -> String) -> String {
    let words: Vec<_> = split(text)
        .iter()
        .enumerate()
        .map(|(index, word)| change(index, word))
        .collect();
    words.join(separator)
}

/// Returns the words of a text with a capital letter at each start. A text without a space
/// is a name, so the function divides it.
pub fn title(text: &str) -> String {
    let has_lowercase = text.contains(char::is_lowercase);
    if is_name(text) {
        return join(text, " ", |_, word| capital_or_acronym(word, has_lowercase));
    }
    let words = text.split_inclusive(char::is_whitespace);
    words
        .map(|word| capital_or_acronym(word, has_lowercase))
        .collect()
}

/// Returns the text with a capital letter at the start of each sentence.
pub fn sentence(text: &str) -> String {
    let divided;
    let text = if is_name(text) {
        divided = split(text).join(" ");
        divided.as_str()
    } else {
        text
    };
    let has_lowercase = text.contains(char::is_lowercase);
    let mut is_start = true;
    let mut result = String::with_capacity(text.len());
    for word in text.split_inclusive(char::is_whitespace) {
        let letters = word.trim_matches(|c: char| !c.is_alphanumeric());
        let is_pronoun = letters == "I" || letters.starts_with("I'") || letters.starts_with("I’");
        if letters.is_empty() {
            result.push_str(word);
        } else if is_start {
            result.push_str(&capital_or_acronym(word, has_lowercase));
        } else if is_pronoun || is_acronym(letters, has_lowercase) {
            result.push_str(word);
        } else {
            result.push_str(&word.to_lowercase());
        }
        let end = word.trim_end().trim_end_matches(['"', '\'', ')', '”', '’']);
        is_start =
            end.ends_with(['.', '!', '?', '。', '！', '？']) || (is_start && letters.is_empty());
    }
    result
}

/// Returns whether a text is one name, such as `userName` or `user_name`.
fn is_name(text: &str) -> bool {
    let text = text.trim();
    !text.contains(char::is_whitespace)
        && text
            .chars()
            .all(|c| !matches!(class(c), Class::Separator) || matches!(c, '_' | '-' | '.' | '/'))
        && split(text).len() > 1
}

/// Returns whether a word consists of capital letters in a text with lowercase letters.
fn is_acronym(word: &str, has_lowercase: bool) -> bool {
    has_lowercase
        && word.chars().filter(|c| c.is_uppercase()).count() > 1
        && !word.contains(char::is_lowercase)
}

/// Changes the first letter of a word to uppercase, and the others to lowercase. Signs
/// before the letter and an acronym stay.
fn capital_or_acronym(word: &str, has_lowercase: bool) -> String {
    let start = word.find(char::is_alphanumeric).unwrap_or(word.len());
    let (signs, letters) = word.split_at(start);
    if is_acronym(letters, has_lowercase) {
        return word.to_owned();
    }
    format!("{signs}{}", capitalize(letters))
}
