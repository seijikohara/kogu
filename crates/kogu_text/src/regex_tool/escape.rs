//! The meaning of escapes and of sets of characters in a regular expression.

/// What an escape matches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Meaning {
    /// One character.
    Character(char),
    /// One character of several.
    Set(String),
    /// A place without a character.
    Place(String),
    /// A part with any length.
    Other(String),
}

/// Reads an escape after its `\`. Returns the meaning and the number of bytes.
pub fn read(text: &str) -> (Meaning, usize) {
    let Some(first) = text.chars().next() else {
        return (Meaning::Character('\\'), 0);
    };
    let rest = &text[first.len_utf8()..];
    let set = |phrase: &str| (Meaning::Set(phrase.to_owned()), 1);
    let place = |phrase: &str| (Meaning::Place(phrase.to_owned()), 1);
    let character = |character: char| (Meaning::Character(character), 1);
    match first {
        'd' => set("A digit"),
        'D' => set("Any character except a digit"),
        'w' => set("A letter, a digit, or an underscore"),
        'W' => set("Any character except letters, digits, and underscores"),
        's' => set("A space or a line end"),
        'S' => set("Any character except spaces and line ends"),
        'h' => set("A hexadecimal digit"),
        'H' => set("Any character except a hexadecimal digit"),
        'N' => set("Any character except a line feed"),
        'O' => set("Any character"),
        'R' => (Meaning::Other("A line end".to_owned()), 1),
        'b' | 'B' => boundary(first, rest),
        '<' => place("The start of a word"),
        '>' => place("The end of a word"),
        'A' => place("The start of the text"),
        'z' => place("The end of the text"),
        'Z' => place("The end of the text, or the place before the last line ends"),
        'G' => place("The end of the previous match"),
        'K' => place("The match starts here"),
        'n' => character('\n'),
        'r' => character('\r'),
        't' => character('\t'),
        'f' => character('\u{c}'),
        'v' => character('\u{b}'),
        'a' => character('\u{7}'),
        'e' => character('\u{1b}'),
        'p' | 'P' => property(first == 'P', rest),
        'x' => code(rest, 2),
        'u' => code(rest, 4),
        'U' => code(rest, 8),
        'k' | 'g' => {
            let close = match rest.chars().next() {
                Some('<') => '>',
                Some('\'') => '\'',
                _ => return (Meaning::Character(first), 1),
            };
            let Some(length) = rest[1..].find(close) else {
                return (Meaning::Character(first), 1);
            };
            let name = &rest[1..=length];
            let phrase = if first == 'k' {
                same_text(name)
            } else {
                format!("The pattern of group {name}")
            };
            (Meaning::Other(phrase), length + 3)
        }
        '1'..='9' => {
            let digits = text.bytes().take_while(u8::is_ascii_digit).count();
            (Meaning::Other(same_text(&text[..digits])), digits)
        }
        other => (Meaning::Character(other), other.len_utf8()),
    }
}

/// Returns the phrase for a reference to the match of a group.
pub fn same_text(group: &str) -> String {
    format!("The same text as group {group}")
}

fn boundary(first: char, rest: &str) -> (Meaning, usize) {
    let kinds = [
        ("{start}", "The start of a word"),
        ("{end}", "The end of a word"),
        ("{start-half}", "No word character before the place"),
        ("{end-half}", "No word character after the place"),
    ];
    let kind = kinds.iter().find(|(name, _)| rest.starts_with(name));
    let (phrase, length) = match kind {
        Some((name, phrase)) if first == 'b' => (*phrase, name.len()),
        _ if first == 'b' => ("The start or the end of a word", 0),
        _ => ("Not the start or the end of a word", 0),
    };
    (Meaning::Place(phrase.to_owned()), length + 1)
}

/// Reads a Unicode property after its `\p`.
fn property(is_negated: bool, rest: &str) -> (Meaning, usize) {
    let (name, length) = match rest.strip_prefix('{') {
        Some(inner) => {
            let length = inner.find('}').unwrap_or(inner.len());
            (&inner[..length], (length + 2).min(rest.len()))
        }
        None => {
            let length = rest.chars().next().map_or(0, char::len_utf8);
            (&rest[..length], length)
        }
    };
    let (is_negated, name) = match name.strip_prefix('^') {
        Some(name) => (!is_negated, name),
        None => (is_negated, name),
    };
    let verb = if is_negated { "without" } else { "with" };
    let phrase = format!("A character {verb} the Unicode property {name}");
    (Meaning::Set(phrase), length + 1)
}

/// Reads the number of a character after `\x`, `\u`, or `\U`.
fn code(rest: &str, digits: usize) -> (Meaning, usize) {
    let (number, length) = match rest.strip_prefix('{') {
        Some(inner) => {
            let length = inner.find('}').unwrap_or(inner.len());
            (&inner[..length], (length + 2).min(rest.len()))
        }
        None => {
            let is_hex = |byte: &u8| byte.is_ascii_hexdigit();
            let length = rest.bytes().take(digits).take_while(is_hex).count();
            (&rest[..length], length)
        }
    };
    let character = u32::from_str_radix(number.trim(), 16)
        .ok()
        .and_then(char::from_u32);
    let character = character.unwrap_or(char::REPLACEMENT_CHARACTER);
    (Meaning::Character(character), length + 1)
}

/// Returns a text in quotes. Characters without a shape have an escape.
pub fn quote(text: &str) -> String {
    let text: String = text
        .chars()
        .flat_map(|character| match character {
            // The text is no code, so quotes need no escape.
            '"' | '\'' | '\\' => character.to_string().chars().collect::<Vec<_>>(),
            _ => character.escape_debug().collect(),
        })
        .collect();
    format!("\"{text}\"")
}

/// Describes the content of a set of characters, without its brackets.
pub fn describe_class(content: &str) -> String {
    let (is_negated, content) = match content.strip_prefix('^') {
        Some(content) => (true, content),
        None => (false, content),
    };
    let start = if is_negated {
        "Any character except "
    } else {
        "One of "
    };
    // An operation between two sets has no short description.
    let items = if set_operation(content).is_some() {
        None
    } else {
        class_items(content)
    };
    match items {
        Some(items) if !is_negated && items.len() == 1 && !items[0].is_character => {
            let mut phrase = items[0].phrase.clone();
            if let Some(first) = phrase.get_mut(..1) {
                first.make_ascii_uppercase();
            }
            phrase
        }
        Some(items) => {
            let items: Vec<_> = items.into_iter().map(|item| item.phrase).collect();
            format!("{start}{}", items.join(", "))
        }
        None => format!("{start}the set [{content}]"),
    }
}

/// Returns the sign of the first operation between two sets, such as `&&`. The text starts
/// after the `[` of the set.
pub fn set_operation(content: &str) -> Option<&'static str> {
    let mut rest = set_start(content);
    while let Some(character) = rest.chars().next() {
        let sign = ["&&", "--", "~~"]
            .into_iter()
            .find(|sign| rest.starts_with(sign));
        if sign.is_some() {
            return sign;
        }
        rest = &rest[character.len_utf8()..];
        match character {
            '\\' => rest = rest.get(rest.chars().next()?.len_utf8()..)?,
            '[' => rest = set_start(rest),
            _ => {}
        }
    }
    None
}

/// Skips the characters at the start of a set that cannot start an operation.
fn set_start(content: &str) -> &str {
    let content = content.strip_prefix('^').unwrap_or(content);
    content.trim_start_matches('-')
}

/// Returns whether a set contains an escape such as `\h`.
pub fn contains_escape(content: &str, letter: char) -> bool {
    let mut characters = content.chars();
    while let Some(character) = characters.next() {
        if character == '\\' && characters.next() == Some(letter) {
            return true;
        }
    }
    false
}

/// An entry of a set.
struct Item {
    phrase: String,
    /// Whether the entry is a character or a range.
    is_character: bool,
}

/// Returns the entries of a set, or `None` for a set inside the set.
fn class_items(content: &str) -> Option<Vec<Item>> {
    let mut items = Vec::new();
    let mut rest = set_start(content);
    if rest.len() < content.len() {
        // The engine reads each hyphen at the start as a character, and not as a range.
        items.push(Item {
            phrase: quote("-"),
            is_character: true,
        });
    }
    let read_one = |rest: &mut &str| -> Option<Meaning> {
        let first = rest.chars().next()?;
        let (meaning, length) = if first == '\\' {
            let (meaning, length) = read(&rest[1..]);
            let meaning = match meaning {
                // In a set, `\b` is no place.
                Meaning::Place(_) => Meaning::Character('\u{8}'),
                meaning => meaning,
            };
            (meaning, length + 1)
        } else {
            (Meaning::Character(first), first.len_utf8())
        };
        *rest = rest.get(length..)?;
        Some(meaning)
    };
    while !rest.is_empty() {
        if let Some(inner) = rest.strip_prefix("[:") {
            let end = inner.find(":]")?;
            let phrase = posix(&inner[..end])?.to_owned();
            items.push(Item {
                phrase,
                is_character: false,
            });
            rest = &inner[end + 2..];
            continue;
        }
        if rest.starts_with('[') {
            return None;
        }
        let first = match read_one(&mut rest)? {
            Meaning::Character(character) => character,
            Meaning::Set(phrase) | Meaning::Place(phrase) | Meaning::Other(phrase) => {
                let mut phrase = phrase;
                if let Some(first) = phrase.get_mut(..1) {
                    first.make_ascii_lowercase();
                }
                items.push(Item {
                    phrase,
                    is_character: false,
                });
                continue;
            }
        };
        let mut after = rest.strip_prefix('-').unwrap_or_default();
        let phrase = if after.is_empty() {
            quote(&first.to_string())
        } else {
            let Some(Meaning::Character(last)) = read_one(&mut after) else {
                return None;
            };
            rest = after;
            format!(
                "{} to {}",
                quote(&first.to_string()),
                quote(&last.to_string())
            )
        };
        items.push(Item {
            phrase,
            is_character: true,
        });
    }
    Some(items)
}

/// Returns the meaning of a named set, such as `alpha` in `[[:alpha:]]`.
fn posix(name: &str) -> Option<&'static str> {
    Some(match name {
        "alnum" => "a letter or a digit from ASCII",
        "alpha" => "a letter from ASCII",
        "ascii" => "a character from ASCII",
        "blank" => "a space or a tab",
        "cntrl" => "a control character",
        "digit" => "a digit from ASCII",
        "graph" => "a visible character from ASCII",
        "lower" => "a lowercase letter from ASCII",
        "print" => "a visible character or a space from ASCII",
        "punct" => "a punctuation character from ASCII",
        "space" => "a space or a line end",
        "upper" => "an uppercase letter from ASCII",
        "word" => "a letter, a digit, or an underscore from ASCII",
        "xdigit" => "a hexadecimal digit",
        _ => return None,
    })
}
