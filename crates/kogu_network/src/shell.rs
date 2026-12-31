//! The words of a shell command.

use std::{iter::Peekable, str::Chars};

/// The parameters of a shell with a name of one character, such as `$?` for the last status.
const SPECIAL_PARAMETERS: &str = "?#@*!$-";

/// The words of one command.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Words {
    /// The words without their quotes.
    pub words: Vec<String>,
    /// The parts that a shell would replace: variables, such as `$TOKEN`, `$1`, or `$?`, and
    /// `$(…)` or `` `…` `` for a command. The words still contain the parts.
    pub variables: Vec<String>,
    /// Whether the text contains more after the end of the command, such as `| jq`.
    pub has_more: bool,
}

/// Splits the first command of a text as a POSIX shell does. Returns `None` if a quote has
/// no end.
pub fn words(text: &str) -> Option<Words> {
    let mut result = Words::default();
    let mut characters = text.chars().peekable();
    // The word is `None` between two words. An escape can contain any byte.
    let mut word: Option<Vec<u8>> = None;
    while let Some(character) = characters.next() {
        match character {
            '\\' => match characters.next() {
                Some('\n') => {}
                Some('\r') => {
                    characters.next_if_eq(&'\n');
                }
                Some(next) => push(word.get_or_insert_default(), next),
                None => {}
            },
            '\'' => {
                let word = word.get_or_insert_default();
                loop {
                    match characters.next()? {
                        '\'' => break,
                        next => push(word, next),
                    }
                }
            }
            '"' => quoted(
                &mut characters,
                word.get_or_insert_default(),
                &mut result.variables,
            )?,
            '$' if characters.next_if_eq(&'\'').is_some() => {
                escaped(&mut characters, word.get_or_insert_default())?;
            }
            '$' | '`' => replaced(
                character,
                &mut characters,
                word.get_or_insert_default(),
                &mut result.variables,
            )?,
            ' ' | '\t' => finish(&mut word, &mut result.words),
            '#' if word.is_none() => while characters.next_if(|next| *next != '\n').is_some() {},
            // A URL without quotes often contains the character between two parameters.
            '&' if word.is_some() && characters.peek().is_some_and(|c| c.is_alphanumeric()) => {
                push(word.get_or_insert_default(), '&');
            }
            '\n' | '\r' | ';' | '|' | '&' | '<' | '>' | '(' | ')' => {
                finish(&mut word, &mut result.words);
                if !result.words.is_empty() {
                    let is_separator = |c: char| c.is_whitespace() || c == ';';
                    result.has_more = matches!(character, '|' | '&' | '<' | '>')
                        || characters.any(|next| !is_separator(next));
                    return Some(result);
                }
            }
            next => push(word.get_or_insert_default(), next),
        }
    }
    finish(&mut word, &mut result.words);
    Some(result)
}

fn push(word: &mut Vec<u8>, character: char) {
    word.extend_from_slice(character.encode_utf8(&mut [0; 4]).as_bytes());
}

fn finish(word: &mut Option<Vec<u8>>, words: &mut Vec<String>) {
    if let Some(word) = word.take() {
        words.push(String::from_utf8_lossy(&word).into_owned());
    }
}

/// Reads the part after a `$` or a `` ` ``, and records it. A variable stays in the text.
/// Returns `None` if a command has no end.
fn replaced(
    first: char,
    characters: &mut Peekable<Chars<'_>>,
    word: &mut Vec<u8>,
    variables: &mut Vec<String>,
) -> Option<()> {
    push(word, first);
    let (end, name) = if first == '`' {
        ('`', "`…`")
    } else if characters.next_if_eq(&'(').is_some() {
        push(word, '(');
        (')', "$(…)")
    } else {
        variable(characters, word, variables);
        return Some(());
    };
    // The text of the command can contain a secret, so the name does not contain it.
    if !variables.iter().any(|variable| variable == name) {
        variables.push(name.to_owned());
    }
    command(end, characters, word)
}

/// Copies a command inside a word until its end. Returns `None` if it has no end.
fn command(end: char, characters: &mut Peekable<Chars<'_>>, word: &mut Vec<u8>) -> Option<()> {
    // The ends of the open parts. A recursion could need too much of the stack.
    let mut ends = vec![end];
    while let Some(end) = ends.last().copied() {
        let next = characters.next()?;
        push(word, next);
        match next {
            '\\' => push(word, characters.next()?),
            _ if next == end => {
                ends.pop();
            }
            // The first `` ` `` without an escape is the end in all cases.
            _ if end == '`' => {}
            '`' => ends.push('`'),
            '$' if characters.next_if_eq(&'(').is_some() => {
                push(word, '(');
                ends.push(')');
            }
            '(' if end == ')' => ends.push(')'),
            '"' => ends.push('"'),
            '\'' if end == ')' => loop {
                let next = characters.next()?;
                push(word, next);
                if next == '\'' {
                    break;
                }
            },
            _ => {}
        }
    }
    Some(())
}

/// Records the variable at the position after a `$`: a name, a number, or a special
/// parameter. The caller copies the text of the variable.
fn variable(characters: &mut Peekable<Chars<'_>>, word: &mut Vec<u8>, variables: &mut Vec<String>) {
    let is_part = |character: &char| character.is_ascii_alphanumeric() || *character == '_';
    let mut rest = characters.clone();
    let has_brace = rest.next_if_eq(&'{').is_some();
    if has_brace {
        // `${#NAME}` is the length of a variable, and `${!NAME}` contains a name.
        let mut name = rest.clone();
        if name.next_if(|next| matches!(next, '#' | '!')).is_some()
            && name.peek().is_some_and(is_part)
        {
            rest = name;
        }
    }
    let name: String = match rest.peek() {
        // A number without a `{` has one digit.
        Some('0'..='9') if !has_brace => rest.take(1).collect(),
        Some('0'..='9') => rest.take_while(char::is_ascii_digit).collect(),
        Some(first) if is_part(first) => rest.take_while(is_part).collect(),
        Some(first) if SPECIAL_PARAMETERS.contains(*first) => rest.take(1).collect(),
        _ => return,
    };
    if name == "$" && characters.next_if_eq(&'$').is_some() {
        // The second `$` does not start another variable.
        push(word, '$');
    }
    let name = format!("${name}");
    if !variables.contains(&name) {
        variables.push(name);
    }
}

/// Reads the text until the closing `"`.
fn quoted(
    characters: &mut Peekable<Chars<'_>>,
    word: &mut Vec<u8>,
    variables: &mut Vec<String>,
) -> Option<()> {
    loop {
        match characters.next()? {
            '"' => return Some(()),
            '\\' => match characters.next()? {
                '\n' => {}
                next @ ('"' | '\\' | '$' | '`') => push(word, next),
                next => {
                    push(word, '\\');
                    push(word, next);
                }
            },
            next @ ('$' | '`') => replaced(next, characters, word, variables)?,
            next => push(word, next),
        }
    }
}

/// Reads the text of `$'…'` until the closing `'`. A browser writes the text of a request
/// in the form.
fn escaped(characters: &mut Peekable<Chars<'_>>, word: &mut Vec<u8>) -> Option<()> {
    loop {
        match characters.next()? {
            '\'' => return Some(()),
            '\\' => match characters.next()? {
                'a' => word.push(7),
                'b' => word.push(8),
                'e' | 'E' => word.push(27),
                'f' => word.push(12),
                'n' => word.push(b'\n'),
                'r' => word.push(b'\r'),
                't' => word.push(b'\t'),
                'v' => word.push(11),
                'x' => {
                    let value = number(characters, 0, 16, 2);
                    word.push(u8::try_from(value).unwrap_or(0));
                }
                'u' => push(word, unit(characters)),
                'U' => {
                    let value = number(characters, 0, 16, 8);
                    push(word, char::from_u32(value).unwrap_or('\u{fffd}'));
                }
                first @ '0'..='7' => {
                    let first = first.to_digit(8).unwrap_or(0);
                    let value = number(characters, first, 8, 2);
                    word.push(u8::try_from(value & 0xFF).unwrap_or(0));
                }
                next => push(word, next),
            },
            next => push(word, next),
        }
    }
}

/// Adds up to `limit` digits to a number.
fn number(characters: &mut Peekable<Chars<'_>>, first: u32, radix: u32, limit: usize) -> u32 {
    let mut value = first;
    for _ in 0..limit {
        let digit = characters.peek().and_then(|next| next.to_digit(radix));
        let Some(digit) = digit else { break };
        characters.next();
        value = value.wrapping_mul(radix).wrapping_add(digit);
    }
    value
}

/// Reads the digits after `\u`. A browser writes a character above U+FFFF as two units of
/// UTF-16.
fn unit(characters: &mut Peekable<Chars<'_>>) -> char {
    let first = number(characters, 0, 16, 4);
    if let Some(character) = char::from_u32(first) {
        return character;
    }
    let mut rest = characters.clone();
    if rest.next() == Some('\\') && rest.next() == Some('u') {
        let second = number(&mut rest, 0, 16, 4);
        let units = [first, second].map(|unit| u16::try_from(unit).unwrap_or(0));
        if let Some(Ok(character)) = char::decode_utf16(units).next() {
            *characters = rest;
            return character;
        }
    }
    char::REPLACEMENT_CHARACTER
}

/// Returns whether cURL would replace a part of a URL without the option `--globoff`.
pub fn has_pattern(url: &str) -> bool {
    url.contains(['[', ']', '{', '}'])
}

/// Writes a word for a POSIX shell, with quotes only if they are necessary.
pub fn quote(word: &str) -> String {
    let is_safe = |c: char| c.is_ascii_alphanumeric() || "-_./:=@%+,".contains(c);
    if !word.is_empty() && word.chars().all(is_safe) {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(text: &str) -> Vec<String> {
        words(text).unwrap().words
    }

    #[test]
    fn the_words_are_equal_to_the_ones_of_a_shell() {
        // The expected words are the output of `printf "[%s]" …` in zsh 5.9.
        assert_eq!(
            split(r#"a 'b c' "d\"e\f" g\ h"#),
            ["a", "b c", "d\"e\\f", "g h"]
        );
        assert_eq!(split("a \\\n  b \\\r\n c''d"), ["a", "b", "cd"]);
        assert_eq!(split("a '' \"\""), ["a", "", ""]);
        assert_eq!(split(r"$'a\'b\n\x41\101\u5024\t'"), ["a'b\nAA値\t"]);
        assert_eq!(split(r"$'\xe5\x80\xa4\0'"), ["値\0"]);
        assert_eq!(split("# note\na b # c"), ["a", "b"]);
        assert_eq!(split("  "), Vec::<String>::new());
    }

    #[test]
    fn a_browser_writes_an_emoji_as_two_units() {
        assert_eq!(split(r"$'\ud83d\ude00\u0021'"), ["😀!"]);
        assert_eq!(split(r"$'\ud83dx'"), ["\u{fffd}x"]);
    }

    #[test]
    fn the_first_command_ends_at_an_operator() {
        let found = words("a b | jq .").unwrap();
        assert_eq!(found.words, ["a", "b"]);
        assert!(found.has_more);
        assert!(words("a ;\nb").unwrap().has_more);
        assert!(!words("a b;\n").unwrap().has_more);
        assert_eq!(
            split("a http://b/?c=1&d=2 e"),
            ["a", "http://b/?c=1&d=2", "e"]
        );
        assert_eq!(split("a b & c"), ["a", "b"]);
    }

    #[test]
    fn a_variable_keeps_its_name() {
        let found = words(r#"a "x $TOKEN ${B_2}" '$no' $5 $TOKEN"#).unwrap();
        assert_eq!(found.words[1], "x $TOKEN ${B_2}");
        assert_eq!(found.variables, ["$TOKEN", "$B_2", "$5"]);
    }

    #[test]
    fn a_special_parameter_is_a_variable() {
        // `/bin/sh -c 'printf "[%s]" …' sh one two` replaces each part.
        for (text, expected) in [
            ("$1", "$1"),
            ("${1}", "$1"),
            ("${1:-x}", "$1"),
            ("${12}", "$12"),
            // A shell reads only one digit without a `{`.
            ("$12", "$1"),
            ("$?", "$?"),
            ("${?}", "$?"),
            ("$#", "$#"),
            ("${#}", "$#"),
            ("${#NAME}", "$NAME"),
            ("$@", "$@"),
            ("$*", "$*"),
            ("$!", "$!"),
            ("$$", "$$"),
            // The second `$` belongs to the first one.
            ("$$NAME", "$$"),
            ("$-", "$-"),
        ] {
            for word in [text.to_owned(), format!("\"{text}\"")] {
                let found = words(&format!("a {word} b")).unwrap();
                assert_eq!(found.words, ["a", text, "b"], "{word}");
                assert_eq!(found.variables, [expected], "{word}");
            }
            let quoted = words(&format!("a '{text}'")).unwrap();
            assert_eq!(quoted.words, ["a", text]);
            assert_eq!(quoted.variables, Vec::<String>::new(), "{text}");
        }
        // A shell keeps a `$` before another character.
        let found = words("a $ \"$\" $/ $% \\$1 $").unwrap();
        assert_eq!(found.words, ["a", "$", "$", "$/", "$%", "$1", "$"]);
        assert_eq!(found.variables, Vec::<String>::new());
    }

    #[test]
    fn a_command_inside_a_word_is_a_variable() {
        // `/bin/sh` also passes five words after the first one to a command.
        let text = r#"a "x $(b "c)" 'd') y" `e f` $(g (h) ')' \)) 'n$(o)`p`' "\$(q) \`""#;
        let found = words(text).unwrap();
        assert_eq!(
            found.words,
            [
                "a",
                r#"x $(b "c)" 'd') y"#,
                "`e f`",
                r"$(g (h) ')' \))",
                "n$(o)`p`",
                "$(q) `",
            ]
        );
        assert_eq!(found.variables, ["$(…)", "`…`"]);
        assert!(!found.has_more);
        // The command runs in the quotation marks of a header.
        let found = words("a \"X: `b`\" c").unwrap();
        assert_eq!(found.words, ["a", "X: `b`", "c"]);
        assert_eq!(found.variables, ["`…`"]);
        for text in ["a $(b", "a `b", "a \"$(b\"", "a $(b ')"] {
            assert_eq!(words(text), None, "{text}");
        }
        // A deep text must not stop the app.
        assert_eq!(words(&format!("a {}", "\"$(".repeat(300_000))), None);
    }

    #[test]
    fn a_quote_without_an_end_is_no_command() {
        for text in ["'a", "\"a", "$'a", "\"a\\"] {
            assert_eq!(words(text), None, "{text}");
        }
        assert_eq!(split("a\\"), ["a"]);
    }

    #[test]
    fn a_quoted_word_is_one_word() {
        for word in [
            "", "a", "a b", "it's", "$HOME", "値", "a\nb", "\\", "~", "a&b",
        ] {
            assert_eq!(split(&format!("x {}", quote(word))), ["x", word]);
        }
        assert_eq!(
            quote("https://example.com/a-b_c.d"),
            "https://example.com/a-b_c.d"
        );
    }
}
