//! The text that replaces each match.

use std::ops::Range;

use kogu_tool::Problem;

/// A part of a replacement.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Part {
    Text(String),
    /// The number of a group. The number 0 is the complete match.
    Group(usize),
}

/// A replacement with references to the groups of a pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replacement(Vec<Part>);

impl Replacement {
    /// Reads a replacement in the forms of many languages.
    ///
    /// - `$1`, `${1}`, `${name}`, `$<name>`, `\1`, `\g<name>`, and `\k<name>` are groups.
    /// - `$&`, `$0`, and `\0` are the complete match.
    /// - `$$` is a dollar sign, and `${}` is an empty text.
    /// - `\n`, `\r`, `\t`, and `\\` are the usual characters.
    ///
    /// `names` contains the name of each group, and starts with the complete match.
    ///
    /// # Errors
    ///
    /// Returns a problem if the pattern does not contain a group.
    pub fn parse(text: &str, names: &[Option<String>]) -> Result<Self, Problem> {
        let mut parts = Vec::new();
        let mut plain = String::new();
        let mut index = 0;
        while let Some(character) = text[index..].chars().next() {
            let rest = &text[index + character.len_utf8()..];
            let reference = match character {
                '$' => dollar(rest, names.len()),
                '\\' => backslash(rest, names.len()),
                _ => None,
            };
            let Some((reference, length)) = reference else {
                plain.push(character);
                index += character.len_utf8();
                continue;
            };
            let place = index..index + 1 + length;
            index = place.end;
            match reference {
                Reference::Text(text) => plain.push_str(text),
                Reference::Group(name) => {
                    let group = find(name, names, place)?;
                    if !plain.is_empty() {
                        parts.push(Part::Text(std::mem::take(&mut plain)));
                    }
                    parts.push(Part::Group(group));
                }
            }
        }
        if !plain.is_empty() {
            parts.push(Part::Text(plain));
        }
        Ok(Self(parts))
    }

    /// Adds the replacement of one match to a result.
    pub fn write(&self, text: &str, groups: &[Option<Range<usize>>], result: &mut String) {
        for part in &self.0 {
            match part {
                Part::Text(plain) => result.push_str(plain),
                Part::Group(group) => {
                    if let Some(Some(range)) = groups.get(*group) {
                        result.push_str(&text[range.clone()]);
                    }
                }
            }
        }
    }
}

enum Reference<'a> {
    Text(&'static str),
    Group(&'a str),
}

/// Reads a reference after its `$`, and returns it with its number of bytes.
fn dollar(rest: &str, group_count: usize) -> Option<(Reference<'_>, usize)> {
    match rest.chars().next()? {
        '$' => Some((Reference::Text("$"), 1)),
        '&' => Some((Reference::Group("0"), 1)),
        '{' if rest.starts_with("{}") => Some((Reference::Text(""), 2)),
        '{' => named(rest, '}'),
        '<' => named(rest, '>'),
        _ => number(rest, group_count),
    }
}

/// Reads a reference after its `\`, and returns it with its number of bytes.
fn backslash(rest: &str, group_count: usize) -> Option<(Reference<'_>, usize)> {
    match rest.chars().next()? {
        '\\' => Some((Reference::Text("\\"), 1)),
        'n' => Some((Reference::Text("\n"), 1)),
        'r' => Some((Reference::Text("\r"), 1)),
        't' => Some((Reference::Text("\t"), 1)),
        'g' | 'k' if rest[1..].starts_with('<') => {
            let (reference, length) = named(&rest[1..], '>')?;
            Some((reference, length + 1))
        }
        _ => number(rest, group_count),
    }
}

/// Reads a name between two brackets.
fn named(rest: &str, close: char) -> Option<(Reference<'_>, usize)> {
    let end = rest.find(close)?;
    let name = &rest[1..end];
    let is_name = !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_');
    is_name.then_some((Reference::Group(name), end + 1))
}

/// Reads one digit, or two digits if the pattern has so many groups. `$10` is group 1 and
/// a zero in a pattern with one group, as in JavaScript.
fn number(rest: &str, group_count: usize) -> Option<(Reference<'_>, usize)> {
    let digits = rest.bytes().take(2).take_while(u8::is_ascii_digit).count();
    let is_group = |length: &usize| {
        let number = rest[..*length].parse::<usize>();
        number.is_ok_and(|number| number < group_count)
    };
    let length = (1..=digits).rev().find(is_group).unwrap_or(digits);
    (length > 0).then(|| (Reference::Group(&rest[..length]), length))
}

fn find(name: &str, names: &[Option<String>], place: Range<usize>) -> Result<usize, Problem> {
    let position = names
        .iter()
        .position(|other| other.as_deref() == Some(name));
    let number = name.parse().ok().filter(|number| *number < names.len());
    position.or(number).ok_or_else(|| {
        let hint = match names.len() - 1 {
            0 => "Put parentheses around a part of the pattern.".to_owned(),
            1 => "The pattern has only the group 1.".to_owned(),
            count => format!("The pattern has the groups 1 to {count}."),
        };
        Problem::new(format!("The pattern has no group \"{name}\"."))
            .hint(hint)
            .in_field("replacement")
            .at(place)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn replaced(replacement: &str) -> Result<String, Problem> {
        let names = [None, Some("year".to_owned()), None];
        let groups = [Some(0..7), Some(0..4), Some(5..7)];
        let mut result = String::new();
        Replacement::parse(replacement, &names)?.write("2026-12", &groups, &mut result);
        Ok(result)
    }

    #[test]
    fn a_reference_has_the_forms_of_many_languages() {
        let cases = [
            ("$2/$1", "12/2026"),
            ("${2}/${year}", "12/2026"),
            ("$<year>.\\2", "2026.12"),
            ("\\g<year>\\k<year>", "20262026"),
            ("[$&] [$0] [\\0]", "[2026-12] [2026-12] [2026-12]"),
            ("$10", "20260"),
            ("$$1 \\\\1", "$1 \\1"),
            ("a\\tb\\n", "a\tb\n"),
            ("${}", ""),
            ("値$2$", "値12$"),
            ("$x \\x ${a-b} $<", "$x \\x ${a-b} $<"),
        ];
        for (replacement, expected) in cases {
            assert_eq!(replaced(replacement).unwrap(), expected, "{replacement}");
        }
    }

    #[test]
    fn a_missing_group_is_a_problem() {
        let problem = replaced("a ${month}").unwrap_err();
        assert_eq!(problem.message, "The pattern has no group \"month\".");
        assert_eq!(problem.hint, "The pattern has the groups 1 to 2.");
        assert_eq!(problem.place, Some(2..10));
        assert_eq!(problem.field, Some("replacement"));
        assert_eq!(replaced("$7").unwrap_err().place, Some(0..2));
    }

    #[test]
    fn a_group_without_a_match_is_empty() {
        let replacement = Replacement::parse("[$1]", &[None, None]).unwrap();
        let mut result = String::new();
        replacement.write("a", &[Some(0..1), None], &mut result);
        assert_eq!(result, "[]");
    }
}
