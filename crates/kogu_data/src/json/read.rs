//! Reads JSON.

use std::ops::Range;

use kogu_tool::{Control, Problem};

use crate::value::{Duplicate, Kind, MAX_DEPTH, Member, Node, collect_duplicates};

/// The byte order mark at the start of some files.
const MARK: &str = "\u{feff}";
/// The number of characters of a wrong word in a message.
const MAX_WORD: usize = 20;
/// The number of digits after `\u`.
const UNIT_DIGITS: usize = 4;

/// The content of a JSON text.
#[derive(Debug, PartialEq, Eq)]
pub struct Json {
    /// The value.
    pub root: Node,
    /// The number of comments. Strict JSON has none.
    pub comments: usize,
    /// The number of commas before a closing bracket. Strict JSON has none.
    pub trailing_commas: usize,
    /// The keys that occur again in the same map.
    pub duplicates: Vec<Duplicate>,
    /// The number of `\u` escapes without the other half of a surrogate pair. The value
    /// has the replacement character instead.
    pub lone_surrogates: usize,
}

/// Reads one JSON value. Comments and trailing commas are permitted.
///
/// # Errors
///
/// Returns a problem with the place of the first error.
pub fn read(source: &str, control: &Control) -> Result<Json, Problem> {
    let mut reader = Reader {
        source,
        position: if source.starts_with(MARK) {
            MARK.len()
        } else {
            0
        },
        depth: 0,
        comments: 0,
        trailing_commas: 0,
        duplicates: Vec::new(),
        lone_surrogates: 0,
        control,
    };
    reader.skip_space()?;
    if reader.peek().is_none() {
        return Err(reader.problem(0..source.len(), "The content has no value.", ""));
    }
    let root = reader.value()?;
    reader.skip_space()?;
    if reader.peek().is_some() {
        return Err(reader.problem(
            reader.word(),
            "The content continues after the end of the first value.",
            "Remove the rest, or put the values into a list.",
        ));
    }
    Ok(Json {
        root,
        comments: reader.comments,
        trailing_commas: reader.trailing_commas,
        duplicates: reader.duplicates,
        lone_surrogates: reader.lone_surrogates,
    })
}

struct Reader<'a> {
    source: &'a str,
    position: usize,
    depth: usize,
    comments: usize,
    trailing_commas: usize,
    duplicates: Vec<Duplicate>,
    lone_surrogates: usize,
    control: &'a Control,
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.source.as_bytes().get(self.position).copied()
    }

    fn rest(&self) -> &str {
        self.source.get(self.position..).unwrap_or_default()
    }

    fn problem(&self, place: Range<usize>, message: impl Into<String>, hint: &str) -> Problem {
        Problem::new(message).hint(hint).at(place)
    }

    /// Returns the bytes of the word at the position, or of one character.
    fn word(&self) -> Range<usize> {
        let is_word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$' | '.' | '+' | '-');
        let word: usize = self
            .rest()
            .chars()
            .take_while(|c| is_word(*c))
            .take(MAX_WORD)
            .map(char::len_utf8)
            .sum();
        let one = self.rest().chars().next().map_or(0, char::len_utf8);
        self.position..self.position + word.max(one)
    }

    fn skip_space(&mut self) -> Result<(), Problem> {
        loop {
            match self.peek() {
                Some(b' ' | b'\t' | b'\n' | b'\r') => self.position += 1,
                Some(b'/') if self.rest().starts_with("//") => {
                    let length = self.rest().find(['\n', '\r']);
                    self.position += length.unwrap_or(self.rest().len());
                    self.comments += 1;
                }
                Some(b'/') if self.rest().starts_with("/*") => {
                    let Some(length) = self.rest()[2..].find("*/") else {
                        return Err(self.problem(
                            self.position..self.position + 2,
                            "The comment has no end.",
                            "Close the comment with */.",
                        ));
                    };
                    self.position += length + 4;
                    self.comments += 1;
                }
                _ => return Ok(()),
            }
        }
    }

    fn value(&mut self) -> Result<Node, Problem> {
        let start = self.position;
        let kind = match self.peek() {
            Some(b'{') => self.map()?,
            Some(b'[') => self.list()?,
            Some(b'"') => Kind::Text(self.text()?),
            Some(b'-' | b'0'..=b'9') => self.number()?,
            _ => self.name()?,
        };
        Ok(Node {
            kind,
            span: start..self.position,
        })
    }

    fn name(&mut self) -> Result<Kind, Problem> {
        let place = self.word();
        let word = &self.source[place.clone()];
        let kind = match word {
            "null" => Kind::Null,
            "true" => Kind::Bool(true),
            "false" => Kind::Bool(false),
            _ => return Err(self.wrong_word(place.clone(), word)),
        };
        self.position = place.end;
        Ok(kind)
    }

    fn wrong_word(&self, place: Range<usize>, word: &str) -> Problem {
        let (message, hint) = match word {
            "" => {
                return self.problem(place, "The content ends before a value.", "Add the value.");
            }
            "," => ("A value is missing before the comma.", "Remove the comma."),
            "}" | "]" => ("A value is missing before the bracket.", "Add the value."),
            "'" | "`" | "“" | "”" => (
                "JSON puts a text into double quotes.",
                "Replace the quotes with \".",
            ),
            "NaN" | "Infinity" | "+Infinity" => {
                let message = format!("JSON has no number {word}.");
                return self.problem(place, message, "Use null or a text.");
            }
            _ => {
                let hint = match word {
                    "True" => "Write true.",
                    "False" => "Write false.",
                    "None" | "undefined" | "nil" => "Write null.",
                    _ => "Put a text into double quotes.",
                };
                return self.problem(place, format!("{word} is not a JSON value."), hint);
            }
        };
        self.problem(place, message, hint)
    }

    fn enter(&mut self) -> Result<Range<usize>, Problem> {
        self.control.check()?;
        let place = self.position..self.position + 1;
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            let message = format!("The content has more than {MAX_DEPTH} levels.");
            return Err(self.problem(place, message, "Use a part of the content."));
        }
        self.position += 1;
        self.skip_space()?;
        Ok(place)
    }

    /// Reads the text after an entry. Returns whether another entry follows.
    fn next_entry(&mut self, open: &Range<usize>, close: u8) -> Result<bool, Problem> {
        self.skip_space()?;
        match self.peek() {
            Some(b',') => {
                self.position += 1;
                self.skip_space()?;
                if self.peek() != Some(close) {
                    return Ok(true);
                }
                self.trailing_commas += 1;
            }
            Some(byte) if byte == close => {}
            None => return Err(self.not_closed(open, close)),
            Some(b'}' | b']') => {
                let message = format!("The bracket {} is missing here.", char::from(close));
                return Err(self.problem(self.word(), message, "Check the order of the brackets."));
            }
            Some(_) => {
                return Err(self.problem(
                    self.word(),
                    "A comma is missing before this entry.",
                    "Add a comma after the previous value.",
                ));
            }
        }
        self.position += 1;
        self.depth -= 1;
        Ok(false)
    }

    fn not_closed(&self, open: &Range<usize>, close: u8) -> Problem {
        let name = if close == b'}' { "object" } else { "list" };
        let hint = format!("Add {} at the end of the {name}.", char::from(close));
        self.problem(open.clone(), format!("The {name} has no end."), &hint)
    }

    fn list(&mut self) -> Result<Kind, Problem> {
        let open = self.enter()?;
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.position += 1;
            self.depth -= 1;
            return Ok(Kind::List(items));
        }
        loop {
            if self.peek().is_none() {
                return Err(self.not_closed(&open, b']'));
            }
            items.push(self.value()?);
            if !self.next_entry(&open, b']')? {
                return Ok(Kind::List(items));
            }
        }
    }

    fn map(&mut self) -> Result<Kind, Problem> {
        let open = self.enter()?;
        let mut members = Vec::new();
        if self.peek() == Some(b'}') {
            self.position += 1;
            self.depth -= 1;
            return Ok(Kind::Map(members));
        }
        loop {
            if self.peek().is_none() {
                return Err(self.not_closed(&open, b'}'));
            }
            members.push(self.member()?);
            if !self.next_entry(&open, b'}')? {
                collect_duplicates(&members, &mut self.duplicates);
                return Ok(Kind::Map(members));
            }
        }
    }

    fn member(&mut self) -> Result<Member, Problem> {
        let start = self.position;
        if self.peek() != Some(b'"') {
            return Err(match self.peek() {
                Some(b',' | b':') => self.problem(
                    self.word(),
                    "A key is missing here.",
                    "Add a key and a value.",
                ),
                _ => self.problem(
                    self.word(),
                    "A key of JSON is in double quotes.",
                    "Put the key into double quotes.",
                ),
            });
        }
        let key = self.text()?;
        let key_span = start..self.position;
        self.skip_space()?;
        if self.peek() != Some(b':') {
            return Err(self.problem(
                key_span,
                "The key has no colon.",
                "Add a colon and a value after the key.",
            ));
        }
        self.position += 1;
        self.skip_space()?;
        let value = self.value()?;
        Ok(Member {
            key,
            key_span,
            value,
        })
    }

    fn number(&mut self) -> Result<Kind, Problem> {
        let place = self.word();
        let number = &self.source[place.start..];
        let is_part = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-');
        let end = number.find(|c| !is_part(c)).unwrap_or(number.len());
        let number = &number[..end];
        let place = place.start..place.start + end;
        if !is_number(number) {
            let digits = number.trim_start_matches('-');
            let (message, hint) = if digits.starts_with("0x") {
                (
                    "JSON has no hexadecimal numbers.",
                    "Write a decimal number.",
                )
            } else if digits.starts_with('0')
                && digits[1..].starts_with(|c: char| c.is_ascii_digit())
            {
                (
                    "A number of JSON does not start with an additional zero.",
                    "Remove the zero, or put the value into double quotes.",
                )
            } else {
                (
                    "The number is not complete or has a wrong character.",
                    "Check the digits.",
                )
            };
            return Err(self.problem(place, message, hint));
        }
        let number = number.to_owned();
        self.position = place.end;
        Ok(Kind::Number(number))
    }

    fn text(&mut self) -> Result<String, Problem> {
        let start = self.position;
        self.position += 1;
        let mut text = String::new();
        loop {
            let rest = self.rest();
            let length = rest.find(|c| c == '"' || c == '\\' || c < ' ');
            let Some(length) = length else {
                return Err(self.problem(
                    start..start + 1,
                    "The text has no end.",
                    "Add a double quote at the end of the text.",
                ));
            };
            text.push_str(&rest[..length]);
            self.position += length;
            match self.peek() {
                Some(b'"') => {
                    self.position += 1;
                    return Ok(text);
                }
                Some(b'\\') => text.push(self.escape()?),
                byte => {
                    let (name, hint) = match byte {
                        Some(b'\t') => ("a tab", "Write \\t instead of the tab."),
                        Some(b'\n' | b'\r') => (
                            "a line break",
                            "Write \\n instead of the line break, or close the text.",
                        ),
                        _ => (
                            "a control character",
                            "Write the character as \\u and four digits.",
                        ),
                    };
                    let place = self.position..self.position + 1;
                    return Err(self.problem(place, format!("The text contains {name}."), hint));
                }
            }
        }
    }

    fn escape(&mut self) -> Result<char, Problem> {
        let start = self.position;
        let letter = self.rest()[1..].chars().next();
        let simple = match letter {
            Some('u') => {
                self.position += 2;
                return self.unit_escape(start);
            }
            Some('b') => '\u{8}',
            Some('f') => '\u{c}',
            Some('n') => '\n',
            Some('r') => '\r',
            Some('t') => '\t',
            Some(c @ ('"' | '\\' | '/')) => c,
            _ => {
                let end = start + 1 + letter.map_or(0, char::len_utf8);
                return Err(self.problem(
                    start..end,
                    "JSON does not have this escape.",
                    "Write \\\\ for a backslash.",
                ));
            }
        };
        self.position += 2;
        Ok(simple)
    }

    fn unit_escape(&mut self, start: usize) -> Result<char, Problem> {
        let first = self.unit(start)?;
        if let Some(character) = char::from_u32(first) {
            return Ok(character);
        }
        let after = self.position;
        if (0xD800..0xDC00).contains(&first) && self.rest().starts_with("\\u") {
            self.position += 2;
            let second = self.unit(after)?;
            if (0xDC00..0xE000).contains(&second) {
                let code = 0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00);
                return Ok(char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER));
            }
            // The second escape is a character of its own.
            self.position = after;
        }
        self.lone_surrogates += 1;
        Ok(char::REPLACEMENT_CHARACTER)
    }

    fn unit(&mut self, start: usize) -> Result<u32, Problem> {
        let digits = self
            .source
            .get(self.position..self.position + UNIT_DIGITS)
            .filter(|digits| digits.bytes().all(|byte| byte.is_ascii_hexdigit()));
        let unit = digits.and_then(|digits| u32::from_str_radix(digits, 16).ok());
        let Some(unit) = unit else {
            return Err(self.problem(
                start..start + 2,
                "The escape \\u needs four hexadecimal digits.",
                "Add the missing digits.",
            ));
        };
        self.position += UNIT_DIGITS;
        Ok(unit)
    }
}

/// Returns whether a text is a number of JSON.
pub fn is_number(text: &str) -> bool {
    let text = text.strip_prefix('-').unwrap_or(text);
    let (text, exponent) = match text.split_once(['e', 'E']) {
        Some((text, exponent)) => (text, Some(exponent)),
        None => (text, None),
    };
    let (whole, fraction) = match text.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (text, None),
    };
    let is_digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let exponent = exponent.map(|text| text.strip_prefix(['+', '-']).unwrap_or(text));
    is_digits(whole)
        && (whole == "0" || !whole.starts_with('0'))
        && fraction.is_none_or(is_digits)
        && exponent.is_none_or(is_digits)
}
