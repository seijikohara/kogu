//! The width of letters, and the two Japanese syllabaries.

use std::{collections::HashMap, sync::LazyLock};

use unicode_normalization::UnicodeNormalization as _;

/// The distance between an ASCII character and its full width form.
const FULL_WIDTH_DISTANCE: u32 = 0xFEE0;
/// The distance between a hiragana and its katakana.
const KANA_DISTANCE: u32 = 0x60;
const VOICED: char = '\u{3099}';
const SEMI_VOICED: char = '\u{309a}';

/// The half width form of each katakana and of each sign for them. The compatibility
/// forms of Unicode define the pairs.
static HALF_KATAKANA: LazyLock<HashMap<char, char>> = LazyLock::new(|| {
    let pairs = ('\u{ff61}'..='\u{ff9f}').filter_map(|half| Some((full_sign(half)?, half)));
    pairs.collect()
});

/// The signs outside ASCII with two widths.
const SIGNS: [(char, char); 7] = [
    ('\u{a2}', '\u{ffe0}'),
    ('\u{a3}', '\u{ffe1}'),
    ('\u{ac}', '\u{ffe2}'),
    ('\u{af}', '\u{ffe3}'),
    ('\u{a6}', '\u{ffe4}'),
    ('\u{a5}', '\u{ffe5}'),
    ('\u{20a9}', '\u{ffe6}'),
];

fn shift(character: char, distance: u32, is_up: bool) -> char {
    let number = u32::from(character);
    let number = if is_up {
        number.checked_add(distance)
    } else {
        number.checked_sub(distance)
    };
    number.and_then(char::from_u32).unwrap_or(character)
}

fn is_half_katakana(character: char) -> bool {
    ('\u{ff61}'..='\u{ff9f}').contains(&character)
}

/// Returns the full width form of a half width katakana or sign. The marks for voiced
/// sounds become combining marks.
fn full_sign(half: char) -> Option<char> {
    if !is_half_katakana(half) {
        return None;
    }
    std::iter::once(half).nfkc().next()
}

/// Changes full width letters, digits, signs, and katakana to half width.
pub fn half(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '\u{ff01}'..='\u{ff5e}' => result.push(shift(character, FULL_WIDTH_DISTANCE, false)),
            '\u{3000}' => result.push(' '),
            '\u{309b}' => result.push('\u{ff9e}'),
            '\u{309c}' => result.push('\u{ff9f}'),
            // A mark after a hiragana belongs to it.
            VOICED | SEMI_VOICED if !result.ends_with(is_half_katakana) => result.push(character),
            _ => {
                if let Some((half, _)) = SIGNS.iter().find(|(_, full)| *full == character) {
                    result.push(*half);
                    continue;
                }
                // A voiced katakana consists of a katakana and a mark. A hiragana has no
                // half width form, so it stays complete.
                let parts: Option<Vec<char>> = std::iter::once(character)
                    .nfd()
                    .map(|part| HALF_KATAKANA.get(&part).copied())
                    .collect();
                match parts {
                    Some(parts) => result.extend(parts),
                    None => result.push(character),
                }
            }
        }
    }
    result
}

/// Changes half width letters, digits, signs, and katakana to full width.
pub fn full(text: &str) -> String {
    let text = full_katakana(text);
    let characters = text.chars().map(|character| match character {
        '!'..='~' => shift(character, FULL_WIDTH_DISTANCE, true),
        ' ' => '\u{3000}',
        _ => {
            let sign = SIGNS.iter().find(|(half, _)| *half == character);
            sign.map_or(character, |(_, full)| *full)
        }
    });
    characters.collect()
}

/// Changes only half width katakana to full width.
fn full_katakana(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut previous = None;
    for character in text.chars() {
        let Some(full) = full_sign(character) else {
            result.push(character);
            previous = None;
            continue;
        };
        if !matches!(full, VOICED | SEMI_VOICED) {
            result.push(full);
            previous = Some(full);
            continue;
        }
        // A katakana and its mark become one character if Unicode has one.
        let base = previous.take();
        let composed = base.and_then(|base| unicode_normalization::char::compose(base, full));
        match composed {
            Some(composed) => {
                result.pop();
                result.push(composed);
            }
            None if full == VOICED => result.push('\u{309b}'),
            None => result.push('\u{309c}'),
        }
    }
    result
}

/// Changes katakana to hiragana.
pub fn hiragana(text: &str) -> String {
    let characters = full_katakana(text);
    let characters = characters.chars().map(|character| match character {
        '\u{30a1}'..='\u{30f6}' | '\u{30fd}' | '\u{30fe}' => shift(character, KANA_DISTANCE, false),
        _ => character,
    });
    characters.collect()
}

/// Changes hiragana to katakana.
pub fn katakana(text: &str) -> String {
    let characters = full_katakana(text);
    let characters = characters.chars().map(|character| match character {
        '\u{3041}'..='\u{3096}' | '\u{309d}' | '\u{309e}' => shift(character, KANA_DISTANCE, true),
        _ => character,
    });
    characters.collect()
}
