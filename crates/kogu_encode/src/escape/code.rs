//! Texts in the source code of a program, with escapes that start with `\`.

use std::{fmt::Write as _, ops::Range};

use kogu_tool::{Problem, place};

/// The language of a program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialect {
    /// JSON.
    Json,
    /// JavaScript and TypeScript.
    JavaScript,
    /// Java.
    Java,
    /// C and C++.
    C,
    /// The form `$'…'` of a shell.
    Shell,
    /// A regular expression.
    Pattern,
}

impl Dialect {
    const fn name(self) -> &'static str {
        match self {
            Self::Json => "JSON",
            Self::JavaScript => "JavaScript",
            Self::Java => "Java",
            Self::C => "C",
            Self::Shell => "The shell",
            Self::Pattern => "A regular expression",
        }
    }

    /// Returns whether the character can be around a text.
    fn is_quote(self, character: char) -> bool {
        character == '"' || (self == Self::JavaScript && matches!(character, '\'' | '`'))
    }

    /// Returns the character for an escape with one letter.
    fn letter(self, letter: char) -> Option<char> {
        use Dialect::{C, Java, JavaScript, Json, Pattern, Shell};
        Some(match (letter, self) {
            ('n', _) => '\n',
            ('r', _) => '\r',
            ('t', _) => '\t',
            ('f', _) => '\u{c}',
            ('b', Json | JavaScript | Java | C | Shell) => '\u{8}',
            ('v', JavaScript | C | Shell | Pattern) => '\u{b}',
            ('a', C | Shell) => '\u{7}',
            ('e', C | Shell) | ('E', Shell) => '\u{1b}',
            ('s', Java) => ' ',
            ('\\' | '"', _) => letter,
            ('/', Json) => letter,
            ('\'', Java | C | Shell) => letter,
            ('?', C | Shell) => letter,
            // An unknown escape of JavaScript is the character itself.
            (_, JavaScript) if !letter.is_ascii_digit() && !matches!(letter, 'x' | 'u') => letter,
            (_, Pattern) if letter.is_ascii_punctuation() || letter == ' ' => letter,
            _ => return None,
        })
    }
}

/// Escapes the characters that a program cannot contain between two `"`. With `is_ascii`,
/// the result has only ASCII characters.
pub fn escape(text: &str, dialect: Dialect, is_ascii: bool) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        let is_control = character.is_ascii_control();
        let is_line_end =
            dialect == Dialect::JavaScript && matches!(character, '\u{2028}' | '\u{2029}');
        match (character, dialect) {
            ('"' | '\\', _) => escaped.extend(['\\', character]),
            ('\n', _) => escaped.push_str("\\n"),
            ('\r', _) => escaped.push_str("\\r"),
            ('\t', _) => escaped.push_str("\\t"),
            ('\u{8}', _) => escaped.push_str("\\b"),
            ('\u{c}', _) => escaped.push_str("\\f"),
            ('\u{b}', Dialect::JavaScript | Dialect::C) => escaped.push_str("\\v"),
            ('\u{7}', Dialect::C) => escaped.push_str("\\a"),
            // A hexadecimal escape of C has no fixed length, so the next character could
            // belong to it. An octal one has at most three digits.
            (_, Dialect::C) if is_control => {
                push(&mut escaped, format_args!("\\{:03o}", u32::from(character)))
            }
            (_, Dialect::JavaScript) if is_control => {
                push(
                    &mut escaped,
                    format_args!("\\x{:02x}", u32::from(character)),
                );
            }
            _ if is_control || is_line_end || (is_ascii && !character.is_ascii()) => {
                for unit in character.encode_utf16(&mut [0; 2]) {
                    push(&mut escaped, format_args!("\\u{unit:04x}"));
                }
            }
            _ => escaped.push(character),
        }
    }
    escaped
}

/// Adds a formatted text. A string accepts all text, so the result has no error.
fn push(text: &mut String, arguments: std::fmt::Arguments<'_>) {
    let _ = text.write_fmt(arguments);
}

/// Returns the content of a text in a program. The marks around the text are optional.
///
/// # Errors
///
/// Returns a problem with the position of the first wrong escape.
pub fn unescape(text: &str, dialect: Dialect) -> Result<String, Problem> {
    let start = text.len() - text.trim_start().len();
    let quote = text[start..]
        .chars()
        .next()
        .filter(|first| dialect.is_quote(*first));
    let mut output = Output::default();
    let mut index = start + quote.map_or(0, char::len_utf8);
    if quote.is_none() {
        // The spaces around a text without marks belong to it.
        index = 0;
    }
    while let Some(character) = text[index..].chars().next() {
        if character == '\\' {
            index = output.escape(text, index, dialect)?;
            continue;
        }
        index += character.len_utf8();
        if Some(character) == quote {
            let rest = text[index..].trim_end();
            if rest.is_empty() {
                return output.finish();
            }
            return Err(continues(index..index + rest.len()));
        }
        output.character(character)?;
    }
    if quote.is_some() {
        return Err(unclosed(start..start + 1));
    }
    output.finish()
}

/// Creates the problem for a text that does not end with its quotation mark.
pub fn unclosed(range: Range<usize>) -> Problem {
    Problem::new("The closing quotation mark is missing.")
        .hint("Add the mark at the end, or remove the first one.")
        .in_field("source")
        .at(range)
}

/// Creates the problem for characters after the last quotation mark.
pub fn continues(range: Range<usize>) -> Problem {
    Problem::new("The text continues after the closing quotation mark.")
        .hint("Paste only one text, or escape the quotation mark inside it.")
        .in_field("source")
        .at(range)
}

/// The meaning of an escape.
enum Piece {
    Character(char),
    /// A part of a character. The languages with 16 bits write some characters as two
    /// escapes.
    Unit(u16),
    /// A byte of UTF-8.
    Byte(u8),
    /// A line that continues after its end.
    Nothing,
}

/// The decoded text.
#[derive(Default)]
pub struct Output {
    bytes: Vec<u8>,
    /// The position of each byte escape in the output and in the source.
    origins: Vec<(usize, Range<usize>)>,
    /// The first half of a character and its position in the source.
    half: Option<(u16, Range<usize>)>,
}

impl Output {
    /// Adds a character.
    ///
    /// # Errors
    ///
    /// Returns a problem if the escape before the character is incomplete.
    pub fn character(&mut self, character: char) -> Result<(), Problem> {
        self.check_half()?;
        self.bytes
            .extend_from_slice(character.encode_utf8(&mut [0; 4]).as_bytes());
        Ok(())
    }

    /// Returns the complete text.
    ///
    /// # Errors
    ///
    /// Returns a problem if the bytes are not UTF-8.
    pub fn finish(mut self) -> Result<String, Problem> {
        self.check_half()?;
        String::from_utf8(self.bytes).map_err(|error| {
            let position = error.utf8_error().valid_up_to();
            let origin = self.origins.into_iter().find(|(at, _)| *at >= position);
            let problem = Problem::new("The escapes contain bytes that are not UTF-8 text.")
                .hint("Check whether the text is complete.")
                .in_field("source");
            match origin {
                Some((_, range)) => problem.at(range),
                None => problem,
            }
        })
    }

    fn check_half(&mut self) -> Result<(), Problem> {
        self.half
            .take()
            .map_or(Ok(()), |(unit, range)| Err(half(unit, range)))
    }

    /// Adds the escape at a position, and returns the position after it.
    ///
    /// # Errors
    ///
    /// Returns a problem if the language has no such escape.
    pub fn escape(&mut self, text: &str, index: usize, dialect: Dialect) -> Result<usize, Problem> {
        let (piece, end) = read_escape(text, index, dialect)?;
        let range = index..end;
        match piece {
            Piece::Character(character) => self.character(character)?,
            Piece::Byte(byte) => {
                self.check_half()?;
                self.origins.push((self.bytes.len(), range));
                self.bytes.push(byte);
            }
            Piece::Nothing => self.check_half()?,
            Piece::Unit(unit) => match (self.half.take(), unit) {
                (None, 0xD800..=0xDBFF) => self.half = Some((unit, range)),
                (Some((first, place)), _) => {
                    let character = char::decode_utf16([first, unit]).next();
                    let Some(Ok(character)) = character else {
                        return Err(half(first, place));
                    };
                    self.character(character)?;
                }
                (None, _) => {
                    let character = char::from_u32(unit.into()).ok_or_else(|| half(unit, range))?;
                    self.character(character)?;
                }
            },
        }
        Ok(end)
    }
}

/// Creates the problem for one half of a character.
fn half(unit: u16, range: Range<usize>) -> Problem {
    let missing = if (0xD800..=0xDBFF).contains(&unit) {
        "second"
    } else {
        "first"
    };
    Problem::new(format!(
        "The escape \\u{unit:04x} is only one half of a character."
    ))
    .hint(format!("Add the {missing} half next to it."))
    .in_field("source")
    .at(range)
}

/// Reads the escape at a `\`. The function returns its meaning and the position after it.
fn read_escape(text: &str, start: usize, dialect: Dialect) -> Result<(Piece, usize), Problem> {
    let wrong = |message: String, end: usize| {
        Problem::new(message)
            .hint("Correct the escape, or write \\\\ for a backslash.")
            .in_field("source")
            .at(start..end)
    };
    let index = start + 1;
    let Some(letter) = text[index..].chars().next() else {
        return Err(wrong("The text ends after a backslash.".to_owned(), index));
    };
    let next = index + letter.len_utf8();
    match (letter, dialect) {
        ('u', _) => return read_unicode(text, start, dialect),
        ('U', Dialect::C | Dialect::Shell) => {
            let limit = 8;
            let end = digits(text, next, 16, limit);
            let is_complete = end - next == limit || (dialect == Dialect::Shell && end > next);
            let value = u32::from_str_radix(&text[next..end], 16).ok();
            let character = value.and_then(char::from_u32).filter(|_| is_complete);
            let message = "The escape \\U needs the eight hexadecimal digits of a character.";
            return character
                .map(|character| (Piece::Character(character), end))
                .ok_or_else(|| wrong(message.to_owned(), end));
        }
        ('x', Dialect::JavaScript | Dialect::Pattern | Dialect::C | Dialect::Shell) => {
            // C reads all digits, and the other languages read two.
            let limit = if dialect == Dialect::C { usize::MAX } else { 2 };
            let end = digits(text, next, 16, limit);
            let is_complete = if matches!(dialect, Dialect::C | Dialect::Shell) {
                end > next
            } else {
                end - next == 2
            };
            if !is_complete {
                let message = "The escape \\x needs two hexadecimal digits.";
                return Err(wrong(message.to_owned(), end));
            }
            let value = u8::from_str_radix(&text[next..end], 16)
                .map_err(|_| wrong("The escape \\x is larger than one byte.".to_owned(), end))?;
            return Ok((byte(value, dialect), end));
        }
        ('0'..='7', Dialect::JavaScript | Dialect::Java | Dialect::C | Dialect::Shell) => {
            let end = digits(text, index, 8, 3);
            let value = u8::from_str_radix(&text[index..end], 8);
            let message = "The octal escape is larger than one byte.";
            let value = value.map_err(|_| wrong(message.to_owned(), end))?;
            return Ok((byte(value, dialect), end));
        }
        ('0', Dialect::Pattern) => return Ok((Piece::Character('\0'), next)),
        ('\n', Dialect::JavaScript | Dialect::Java | Dialect::C) => {
            return Ok((Piece::Nothing, next));
        }
        ('\r', Dialect::JavaScript | Dialect::Java | Dialect::C) => {
            let is_pair = text[next..].starts_with('\n');
            return Ok((Piece::Nothing, next + usize::from(is_pair)));
        }
        _ => {}
    }
    if let Some(character) = dialect.letter(letter) {
        return Ok((Piece::Character(character), next));
    }
    if dialect == Dialect::Shell {
        // The shell keeps the backslash of an unknown escape.
        return Ok((Piece::Character('\\'), index));
    }
    if dialect == Dialect::Pattern {
        return Err(
            Problem::new(format!("The part \\{letter} matches more than one text."))
                .hint("Remove the part. The tool reads only patterns for a fixed text.")
                .in_field("source")
                .at(start..next),
        );
    }
    let shown = place::character(text, index);
    Err(wrong(
        format!("{} has no escape \\{}.", dialect.name(), &text[shown]),
        next,
    ))
}

/// Returns the meaning of an escape with a number up to 255. C and the shell write bytes,
/// and the other languages write characters.
fn byte(value: u8, dialect: Dialect) -> Piece {
    if matches!(dialect, Dialect::C | Dialect::Shell) {
        Piece::Byte(value)
    } else {
        Piece::Character(char::from(value))
    }
}

/// Reads the escape `\u`.
fn read_unicode(text: &str, start: usize, dialect: Dialect) -> Result<(Piece, usize), Problem> {
    const LENGTH: usize = 4;
    let wrong = |message: &str, end: usize| {
        Problem::new(message)
            .hint("Correct the escape, or write \\\\ for a backslash.")
            .in_field("source")
            .at(start..end)
    };
    let mut index = start + 2;
    if matches!(dialect, Dialect::JavaScript | Dialect::Pattern) && text[index..].starts_with('{') {
        index += 1;
        let end = digits(text, index, 16, usize::MAX);
        let is_closed = text[end..].starts_with('}');
        let value = u32::from_str_radix(&text[index..end], 16).ok();
        let character = value.and_then(char::from_u32).filter(|_| is_closed);
        let end = end + usize::from(is_closed);
        return character
            .map(|character| (Piece::Character(character), end))
            .ok_or_else(|| wrong("The escape \\u{…} contains no character.", end));
    }
    if dialect == Dialect::Java {
        // Java accepts more than one `u`.
        index += text[index..].len() - text[index..].trim_start_matches('u').len();
    }
    let end = digits(text, index, 16, LENGTH);
    let is_complete = end - index == LENGTH || (dialect == Dialect::Shell && end > index);
    let value = u16::from_str_radix(&text[index..end], 16);
    match value {
        Ok(value) if is_complete => Ok((Piece::Unit(value), end)),
        _ => Err(wrong("The escape \\u needs four hexadecimal digits.", end)),
    }
}

/// Returns the position after the digits at a position.
fn digits(text: &str, start: usize, radix: u32, limit: usize) -> usize {
    let digits = text[start..].chars().take(limit);
    start + digits.take_while(|c| c.is_digit(radix)).count()
}

/// Escapes the characters with a meaning in a regular expression.
pub fn escape_pattern(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            // Some languages do not accept a backslash before other characters.
            '\\' | '.' | '+' | '*' | '?' | '(' | ')' | '|' | '[' | ']' | '{' | '}' | '^' | '$' => {
                escaped.extend(['\\', character]);
            }
            _ => escaped.push(character),
        }
    }
    escaped
}

/// Returns the text that a regular expression without special parts matches.
///
/// # Errors
///
/// Returns a problem for an escape that matches several characters.
pub fn unescape_pattern(text: &str) -> Result<String, Problem> {
    let mut output = Output::default();
    let mut index = 0;
    while let Some(character) = text[index..].chars().next() {
        if character == '\\' {
            index = output.escape(text, index, Dialect::Pattern)?;
        } else {
            output.character(character)?;
            index += character.len_utf8();
        }
    }
    output.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "He said \"Hi\"\n\tC:\\tmp\u{1}/é🧰\u{2028}";

    /// The values are the output of `json.dumps` in Python 3.15.
    #[test]
    fn json_has_the_values_of_python() {
        let escaped = escape(TEXT, Dialect::Json, false);
        assert_eq!(
            escaped,
            "He said \\\"Hi\\\"\\n\\tC:\\\\tmp\\u0001/é🧰\u{2028}"
        );
        let ascii = escape(TEXT, Dialect::Json, true);
        assert_eq!(
            ascii,
            "He said \\\"Hi\\\"\\n\\tC:\\\\tmp\\u0001/\\u00e9\\ud83e\\uddf0\\u2028"
        );
        assert_eq!(unescape(&escaped, Dialect::Json).unwrap(), TEXT);
        assert_eq!(unescape(&ascii, Dialect::Json).unwrap(), TEXT);
    }

    #[test]
    fn each_language_has_its_escapes() {
        let text = "\0\u{7}\u{8}\u{b}\u{c}\r'\u{7f}é";
        assert_eq!(
            escape(text, Dialect::Json, false),
            "\\u0000\\u0007\\b\\u000b\\f\\r'\\u007fé"
        );
        assert_eq!(
            escape(text, Dialect::JavaScript, true),
            "\\x00\\x07\\b\\v\\f\\r'\\x7f\\u00e9"
        );
        assert_eq!(
            escape(text, Dialect::Java, false),
            "\\u0000\\u0007\\b\\u000b\\f\\r'\\u007fé"
        );
        assert_eq!(
            escape(text, Dialect::C, false),
            "\\000\\a\\b\\v\\f\\r'\\177é"
        );
        assert_eq!(escape("\u{2028}", Dialect::JavaScript, false), "\\u2028");
    }

    #[test]
    fn all_characters_stay_equal_after_both_directions() {
        let text: String = (0..0x3000)
            .chain(0x1F9E0..0x1F9FF)
            .filter_map(char::from_u32)
            .collect();
        for dialect in [
            Dialect::Json,
            Dialect::JavaScript,
            Dialect::Java,
            Dialect::C,
        ] {
            for is_ascii in [false, true] {
                let escaped = escape(&text, dialect, is_ascii);
                assert_eq!(unescape(&escaped, dialect).unwrap(), text, "{dialect:?}");
                let quoted = format!("\"{escaped}\"");
                assert_eq!(unescape(&quoted, dialect).unwrap(), text, "{dialect:?}");
            }
        }
    }

    /// The values are the output of Node.js.
    #[test]
    fn javascript_has_more_escapes() {
        let text = r"'\x41\u{1F9F0}\u3042\0\v\
b\q\/'";
        let expected = "A🧰あ\0\u{b}bq/";
        assert_eq!(unescape(text, Dialect::JavaScript).unwrap(), expected);
        assert_eq!(unescape("`a\"b'`", Dialect::JavaScript).unwrap(), "a\"b'");
    }

    #[test]
    fn java_and_c_have_octal_escapes() {
        assert_eq!(unescape(r"\101\60\0\s", Dialect::Java).unwrap(), "A0\0 ");
        assert_eq!(unescape(r"\uuu3042", Dialect::Java).unwrap(), "あ");
        assert_eq!(unescape(r"\1012\x41", Dialect::C).unwrap(), "A2A");
        assert_eq!(
            unescape(r"\xe3\x81\x82\343\201\202", Dialect::C).unwrap(),
            "ああ"
        );
        assert_eq!(
            unescape(r"\U0001F9F0\?\e", Dialect::C).unwrap(),
            "🧰?\u{1b}"
        );
    }

    fn place(text: &str, dialect: Dialect) -> (String, Range<usize>) {
        let problem = unescape(text, dialect).unwrap_err();
        assert_eq!(problem.field, Some("source"));
        (problem.message, problem.place.unwrap())
    }

    #[test]
    fn a_wrong_escape_has_a_position() {
        let (message, range) = place(r"ab\u12", Dialect::Json);
        assert_eq!(message, "The escape \\u needs four hexadecimal digits.");
        assert_eq!(range, 2..6);
        assert_eq!(place(r"\u12xy", Dialect::Json).1, 0..4);
        assert_eq!(place(r"値\ud83e", Dialect::Json).1, 3..9);
        assert_eq!(place(r"\ud83ex", Dialect::Json).1, 0..6);
        assert_eq!(place(r"\ud83e\n", Dialect::Json).1, 0..6);
        assert_eq!(place(r"\udd16", Dialect::Json).1, 0..6);
        assert_eq!(place(r"\ud83e\ud83e", Dialect::Json).1, 0..6);
        assert_eq!(place(r"a\x41", Dialect::Json).1, 1..3);
        assert_eq!(place(r"a\値", Dialect::Json).1, 1..5);
        assert_eq!(place("a\\", Dialect::Json).1, 1..2);
        assert_eq!(place(r"\x4", Dialect::JavaScript).1, 0..3);
        assert_eq!(place(r"\u{110000}", Dialect::JavaScript).1, 0..10);
        assert_eq!(place(r"\u{41", Dialect::JavaScript).1, 0..5);
        assert_eq!(place(r"\q", Dialect::Java).1, 0..2);
        assert_eq!(place(r"\x141", Dialect::C).1, 0..5);
        assert_eq!(place(r"a\xe3\x41", Dialect::C).1, 1..5);
        assert_eq!(place(r"\UFFFFFFFF", Dialect::C).1, 0..10);
    }

    #[test]
    fn quotation_marks_come_in_pairs() {
        assert_eq!(unescape(" \"a\" \n", Dialect::Json).unwrap(), "a");
        assert_eq!(unescape("\"\"", Dialect::Json).unwrap(), "");
        assert_eq!(unescape("a \"b\"", Dialect::Json).unwrap(), "a \"b\"");
        let (message, range) = place("\"abc", Dialect::Json);
        assert_eq!(message, "The closing quotation mark is missing.");
        assert_eq!(range, 0..1);
        assert_eq!(place("\"a\", \"b\"", Dialect::Json).1, 3..8);
        assert_eq!(place("\"abc\\\"", Dialect::Json).1, 0..1);
        assert_eq!(place("\"", Dialect::Json).1, 0..1);
    }

    #[test]
    fn a_pattern_matches_the_text() {
        // The value is the output of the usual function in the documentation of MDN.
        let text = "a.b*c?[x](y){1}^$|\\/-";
        let escaped = "a\\.b\\*c\\?\\[x\\]\\(y\\)\\{1\\}\\^\\$\\|\\\\/-";
        assert_eq!(escape_pattern(text), escaped);
        assert_eq!(unescape_pattern(escaped).unwrap(), text);
        assert_eq!(escape_pattern("a\n\tb"), "a\\n\\tb");
        assert_eq!(unescape_pattern(r"\n\x41\u3042\-").unwrap(), "\nAあ-");
        let problem = unescape_pattern(r"a\d+").unwrap_err();
        assert_eq!(problem.place, Some(1..3));
        assert!(unescape_pattern("a\\").is_err());
    }
}
