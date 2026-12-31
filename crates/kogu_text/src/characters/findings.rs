//! The search for invisible and misleading characters.

use std::collections::HashSet;

use unicode_properties::{GeneralCategory, UnicodeEmoji as _, UnicodeGeneralCategory as _};
use unicode_script::{Script, UnicodeScript as _};

const JOINER: char = '\u{200d}';
const NON_JOINER: char = '\u{200c}';
/// The flag that starts the flags of regions, such as the one of Scotland.
const BLACK_FLAG: char = '\u{1f3f4}';

/// Why a character needs a check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// The character has no shape and no width.
    Invisible,
    /// The character looks like a space, or like a line end.
    Space,
    /// The character changes the direction of the text.
    Direction,
    /// The character looks like the other character.
    Lookalike(char),
}

/// A character that needs a check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Finding {
    /// The first byte of the character.
    pub offset: usize,
    pub character: char,
    pub reason: Reason,
}

/// Returns the characters that need a check, in the order of the text.
///
/// Characters with a purpose are no findings: the joiners in an emoji and in scripts such
/// as Arabic and Devanagari, and the selectors after an emoji and after a kanji.
pub fn find(text: &str) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut previous = None;
    let mut is_in_flag = false;
    let mut characters = text.char_indices().peekable();
    while let Some((offset, character)) = characters.next() {
        let next = characters.peek().map(|(_, next)| *next);
        let is_tag = ('\u{e0020}'..='\u{e007f}').contains(&character);
        is_in_flag = character == BLACK_FLAG || (is_in_flag && is_tag);
        let has_purpose = (is_tag && is_in_flag)
            || match character {
                JOINER | NON_JOINER => joins(previous, next),
                _ if is_selector(character) => previous.is_some_and(has_variants),
                _ => false,
            };
        if !has_purpose && let Some(reason) = reason(character) {
            findings.push(Finding {
                offset,
                character,
                reason,
            });
        }
        // A joiner after a selector belongs to the character before the selector.
        if !is_selector(character) {
            previous = Some(character);
        }
    }
    findings.extend(lookalikes(text));
    findings.sort_by_key(|finding| finding.offset);
    findings
}

/// Returns why a character without a shape needs a check.
fn reason(character: char) -> Option<Reason> {
    match character {
        '\t' | '\n' | '\r' | ' '..='~' => None,
        '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => {
            Some(Reason::Direction)
        }
        // The ideographic space is usual in Japanese text.
        '\u{3000}' => None,
        // The Braille pattern without a dot looks like a space.
        '\u{2800}' => Some(Reason::Space),
        // The signs around numbers and verses in Arabic, Syriac, and Kaithi have a shape.
        '\u{600}'..='\u{605}'
        | '\u{6dd}'
        | '\u{70f}'
        | '\u{890}'
        | '\u{891}'
        | '\u{8e2}'
        | '\u{110bd}'
        | '\u{110cd}' => None,
        // The characters are letters or marks, but they have no shape.
        '\u{34f}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{3164}' | '\u{ffa0}' => {
            Some(Reason::Invisible)
        }
        _ if is_selector(character) => Some(Reason::Invisible),
        _ => match character.general_category() {
            GeneralCategory::Control | GeneralCategory::Format => Some(Reason::Invisible),
            GeneralCategory::SpaceSeparator
            | GeneralCategory::LineSeparator
            | GeneralCategory::ParagraphSeparator => Some(Reason::Space),
            _ => None,
        },
    }
}

/// Returns whether a character selects the shape of the character before it.
fn is_selector(character: char) -> bool {
    matches!(
        character,
        '\u{180b}'..='\u{180d}' | '\u{180f}' | '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}'
    )
}

/// Returns whether a character has several shapes.
fn has_variants(character: char) -> bool {
    character.is_emoji_char()
        || matches!(character.script(), Script::Han | Script::Mongolian)
        // Mathematical signs also have standard variants.
        || character.general_category() == GeneralCategory::MathSymbol
}

/// Returns whether a joiner between two characters has a purpose.
fn joins(previous: Option<char>, next: Option<char>) -> bool {
    let Some(previous) = previous else {
        return false;
    };
    let is_emoji = |character: char| !character.is_ascii() && character.is_emoji_char();
    if is_emoji(previous) {
        return next.is_some_and(is_emoji);
    }
    // The scripts with letters that change their shape next to other letters.
    let is_cursive = !matches!(
        previous.script(),
        Script::Latin
            | Script::Cyrillic
            | Script::Greek
            | Script::Han
            | Script::Hiragana
            | Script::Katakana
            | Script::Hangul
            | Script::Common
            | Script::Inherited
            | Script::Unknown
    );
    is_cursive && previous.is_alphanumeric()
        || matches!(
            previous.general_category(),
            GeneralCategory::SpacingMark | GeneralCategory::NonspacingMark
        ) && previous.script() != Script::Inherited
}

/// Returns the letters of other scripts that look like a letter or a digit from ASCII.
///
/// A letter is a finding in two cases: its word also has letters from ASCII, or the text
/// has no other letter of its script. A text in Russian has therefore no finding.
fn lookalikes(text: &str) -> Vec<Finding> {
    if text.is_ascii() {
        return Vec::new();
    }
    let mut real_scripts = HashSet::new();
    let mut candidates = Vec::new();
    for word in words(text) {
        let mut has_ascii = false;
        let mut length = 0;
        let start = candidates.len();
        for (offset, character) in word {
            length += 1;
            has_ascii |= character.is_ascii_alphabetic();
            if character.is_ascii() || !can_mislead(character) {
                continue;
            }
            match shape(character) {
                Some(shape) => candidates.push((offset, character, shape, false)),
                None => {
                    real_scripts.insert(character.script());
                }
            }
        }
        // One Greek letter is usually a sign in a formula.
        if length == 1 && text_script(&candidates[start..]) == Some(Script::Greek) {
            candidates.truncate(start);
        }
        for candidate in &mut candidates[start..] {
            candidate.3 = has_ascii;
        }
    }
    let findings = candidates
        .into_iter()
        .filter(|(_, character, _, is_mixed)| {
            let is_symbol = character.script() == Script::Common;
            *is_mixed || is_symbol || !real_scripts.contains(&character.script())
        });
    findings
        .map(|(offset, character, shape, _)| Finding {
            offset,
            character,
            reason: Reason::Lookalike(shape),
        })
        .collect()
}

fn text_script(candidates: &[(usize, char, char, bool)]) -> Option<Script> {
    candidates.first().map(|candidate| candidate.1.script())
}

/// Returns the runs of letters, digits, and marks with their places.
fn words(text: &str) -> impl Iterator<Item = impl Iterator<Item = (usize, char)>> {
    let is_part = |character: char| {
        character.is_alphanumeric()
            || unicode_normalization::char::is_combining_mark(character)
            || character == '_'
    };
    let mut start = 0;
    let words = text.split(move |character: char| !is_part(character));
    words.map(move |word| {
        // The parts are slices of the text, so the difference is the place.
        let offset = start;
        let end = start + word.len();
        start = end + text[end..].chars().next().map_or(0, char::len_utf8);
        word.char_indices()
            .map(move |(index, character)| (offset + index, character))
    })
}

/// Returns whether a letter can stand for a letter from ASCII. Japanese, Chinese, and
/// Korean letters and the full width forms are too different.
fn can_mislead(character: char) -> bool {
    if ('\u{1d400}'..='\u{1d7ff}').contains(&character) {
        return true;
    }
    character.is_alphabetic()
        && !matches!(
            character.script(),
            Script::Latin
                | Script::Common
                | Script::Inherited
                | Script::Han
                | Script::Hiragana
                | Script::Katakana
                | Script::Bopomofo
                | Script::Hangul
        )
}

/// Returns the letter or the digit from ASCII with the same shape, as Unicode Technical
/// Standard 39 defines it.
fn shape(character: char) -> Option<char> {
    let mut buffer = [0; 4];
    let mut shapes = unicode_security::skeleton(character.encode_utf8(&mut buffer));
    let shape = shapes.next()?;
    if shapes.next().is_some() || !shape.is_ascii_alphanumeric() {
        return None;
    }
    // The standard uses the lowercase L for all vertical lines.
    Some(if shape == 'l' && character.is_uppercase() {
        'I'
    } else {
        shape
    })
}

/// Removes invisible characters. A special space becomes a usual space, and a special line
/// end becomes a line feed.
pub fn remove(text: &str, findings: &[Finding]) -> String {
    let mut result = String::with_capacity(text.len());
    let mut end = 0;
    for finding in findings {
        let replacement = match finding.reason {
            Reason::Lookalike(_) => continue,
            Reason::Space if matches!(finding.character, '\u{2028}' | '\u{2029}') => "\n",
            Reason::Space => " ",
            Reason::Invisible | Reason::Direction => "",
        };
        result.push_str(&text[end..finding.offset]);
        result.push_str(replacement);
        end = finding.offset + finding.character.len_utf8();
    }
    result.push_str(&text[end..]);
    result
}
