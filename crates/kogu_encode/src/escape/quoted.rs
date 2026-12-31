//! Texts between quotation marks: cells of CSV, texts of SQL, and arguments of shells.

use kogu_tool::Problem;

use super::code::{Dialect, Output, continues, unclosed};

/// The characters that need quotation marks in a cell. Many programs also accept a
/// semicolon or a tab as the separator.
const SEPARATORS: [char; 5] = [',', ';', '\t', '\r', '\n'];
/// The characters that PowerShell accepts as a single quotation mark.
const POWERSHELL_QUOTES: [char; 5] = ['\'', '‘', '’', '‚', '‛'];

/// Writes a cell of a CSV file by the rules of RFC 4180.
pub fn escape_cell(text: &str) -> String {
    let needs_quotes = text.contains(SEPARATORS)
        || text.contains('"')
        || text.starts_with(char::is_whitespace)
        || text.ends_with(char::is_whitespace);
    if needs_quotes {
        double(text, &['"'], true)
    } else {
        text.to_owned()
    }
}

/// Writes a text of SQL.
pub fn escape_sql(text: &str, has_quotes: bool) -> String {
    double(text, &['\''], has_quotes)
}

/// Writes an argument of PowerShell.
pub fn escape_powershell(text: &str) -> String {
    double(text, &POWERSHELL_QUOTES, true)
}

/// Doubles each quotation mark. The first mark is also around the text.
fn double(text: &str, quotes: &[char], has_quotes: bool) -> String {
    let mut escaped = String::with_capacity(text.len() + 2);
    if has_quotes {
        escaped.push(quotes[0]);
    }
    for character in text.chars() {
        if quotes.contains(&character) {
            escaped.push(character);
        }
        escaped.push(character);
    }
    if has_quotes {
        escaped.push(quotes[0]);
    }
    escaped
}

/// Reads a cell of a CSV file.
///
/// # Errors
///
/// Returns a problem if the last quotation mark is missing or not at the end.
pub fn unescape_cell(text: &str) -> Result<String, Problem> {
    let text = text.strip_suffix('\n').unwrap_or(text);
    let text = text.strip_suffix('\r').unwrap_or(text);
    if text.starts_with('"') {
        undouble(text, 0, &['"'])
    } else {
        Ok(text.to_owned())
    }
}

/// Reads a text of SQL. The quotation marks around the text are optional.
///
/// # Errors
///
/// Returns a problem if the last quotation mark is missing or not at the end.
pub fn unescape_sql(text: &str) -> Result<String, Problem> {
    let start = text.len() - text.trim_start().len();
    if text[start..].starts_with('\'') {
        undouble(text, start, &['\''])
    } else {
        Ok(text.replace("''", "'"))
    }
}

/// Reads the text between the quotation mark at a position and the last one.
fn undouble(text: &str, start: usize, quotes: &[char]) -> Result<String, Problem> {
    let mut content = String::with_capacity(text.len());
    let mut characters = text[start..].char_indices().skip(1).peekable();
    while let Some((index, character)) = characters.next() {
        if !quotes.contains(&character) {
            content.push(character);
            continue;
        }
        if characters
            .next_if(|(_, next)| quotes.contains(next))
            .is_some()
        {
            content.push(character);
            continue;
        }
        let end = start + index + character.len_utf8();
        let rest = text[end..].trim_end();
        return if rest.is_empty() {
            Ok(content)
        } else {
            Err(continues(end..end + rest.len()))
        };
    }
    Err(unclosed(start..start + quote_length(text, start)))
}

fn quote_length(text: &str, start: usize) -> usize {
    text[start..].chars().next().map_or(0, char::len_utf8)
}

/// Reads an argument of PowerShell.
///
/// # Errors
///
/// Returns a problem if the last quotation mark is missing or not at the end, or for a
/// wrong escape.
pub fn unescape_powershell(text: &str) -> Result<String, Problem> {
    let start = text.len() - text.trim_start().len();
    if text[start..].starts_with(POWERSHELL_QUOTES) {
        return undouble(text, start, &POWERSHELL_QUOTES);
    }
    let is_quoted = text[start..].starts_with('"');
    let mut content = String::with_capacity(text.len());
    let mut index = if is_quoted { start + 1 } else { 0 };
    while let Some(character) = text[index..].chars().next() {
        let next = index + character.len_utf8();
        if character == '`' {
            let (character, end) = backtick(text, index)?;
            content.push(character);
            index = end;
            continue;
        }
        index = next;
        if is_quoted && character == '"' {
            if text[next..].starts_with('"') {
                content.push('"');
                index += 1;
                continue;
            }
            let rest = text[next..].trim_end();
            return if rest.is_empty() {
                Ok(content)
            } else {
                Err(continues(next..next + rest.len()))
            };
        }
        content.push(character);
    }
    if is_quoted {
        return Err(unclosed(start..start + 1));
    }
    Ok(content)
}

/// Reads an escape of PowerShell, and returns the position after it.
fn backtick(text: &str, start: usize) -> Result<(char, usize), Problem> {
    let problem = |message: &str, end: usize| {
        Problem::new(message)
            .hint("Correct the escape, or write `` for a backtick.")
            .in_field("source")
            .at(start..end)
    };
    let Some(letter) = text[start + 1..].chars().next() else {
        return Err(problem("The text ends after a backtick.", start + 1));
    };
    let end = start + 1 + letter.len_utf8();
    let character = match letter {
        '0' => '\0',
        'a' => '\u{7}',
        'b' => '\u{8}',
        'e' => '\u{1b}',
        'f' => '\u{c}',
        'n' => '\n',
        'r' => '\r',
        't' => '\t',
        'v' => '\u{b}',
        'u' if text[end..].starts_with('{') => {
            let closed = text[end..].find('}');
            let length = closed.map_or(text.len() - end, |at| at + 1);
            let digits = closed.map_or("", |at| &text[end + 1..end + at]);
            let value = u32::from_str_radix(digits, 16).ok();
            let message = "The escape `u{…} contains no character.";
            let character = value.and_then(char::from_u32);
            let character = character.ok_or_else(|| problem(message, end + length))?;
            return Ok((character, end + length));
        }
        _ => letter,
    };
    Ok((character, end))
}

/// Writes an argument of a POSIX shell. Without quotation marks, a backslash is before
/// each special character.
///
/// # Errors
///
/// Returns a problem for a text with the character NUL. An argument cannot contain it.
pub fn escape_shell(text: &str, has_quotes: bool) -> Result<String, Problem> {
    if let Some(index) = text.find('\0') {
        return Err(
            Problem::new("An argument of a program cannot contain the character NUL.")
                .hint("Remove the character.")
                .in_field("source")
                .at(index..index + 1),
        );
    }
    if has_quotes || text.is_empty() {
        return Ok(format!("'{}'", text.replace('\'', "'\\''")));
    }
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            // A backslash before the end of a line removes the end.
            '\n' => escaped.push_str("'\n'"),
            _ if character.is_ascii_alphanumeric()
                || !character.is_ascii()
                || "_-./:@%+,".contains(character) =>
            {
                escaped.push(character);
            }
            _ => escaped.extend(['\\', character]),
        }
    }
    Ok(escaped)
}

/// Reads an argument of a POSIX shell with all types of quotation marks. Variables and
/// spaces stay in the text.
///
/// # Errors
///
/// Returns a problem if a quotation mark is missing.
pub fn unescape_shell(text: &str) -> Result<String, Problem> {
    let mut output = Output::default();
    let mut index = 0;
    while let Some(character) = text[index..].chars().next() {
        let next = index + character.len_utf8();
        if text[index..].starts_with("$'") {
            index = ansi(text, index, &mut output)?;
            continue;
        }
        match character {
            '\'' => {
                let length = text[next..].find('\'');
                let length = length.ok_or_else(|| unclosed(index..next))?;
                for character in text[next..next + length].chars() {
                    output.character(character)?;
                }
                index = next + length + 1;
            }
            '"' => index = double_quoted(text, index, &mut output)?,
            '\\' => {
                let Some(escaped) = text[next..].chars().next() else {
                    return Err(Problem::new("The text ends after a backslash.")
                        .hint("Write \\\\ for a backslash.")
                        .in_field("source")
                        .at(index..next));
                };
                if escaped != '\n' {
                    output.character(escaped)?;
                }
                index = next + escaped.len_utf8();
            }
            _ => {
                output.character(character)?;
                index = next;
            }
        }
    }
    output.finish()
}

/// Reads the form `"…"`, and returns the position after it.
fn double_quoted(text: &str, start: usize, output: &mut Output) -> Result<usize, Problem> {
    let mut index = start + 1;
    while let Some(character) = text[index..].chars().next() {
        let next = index + character.len_utf8();
        index = next;
        match character {
            '"' => return Ok(next),
            '\\' => match text[next..].chars().next() {
                // The backslash stays before all other characters.
                Some(escaped @ ('$' | '`' | '"' | '\\')) => {
                    output.character(escaped)?;
                    index += 1;
                }
                Some('\n') => index += 1,
                _ => output.character('\\')?,
            },
            _ => output.character(character)?,
        }
    }
    Err(unclosed(start..start + 1))
}

/// Reads the form `$'…'`, and returns the position after it.
fn ansi(text: &str, start: usize, output: &mut Output) -> Result<usize, Problem> {
    let mut index = start + 2;
    while let Some(character) = text[index..].chars().next() {
        match character {
            '\'' => return Ok(index + 1),
            '\\' => index = output.escape(text, index, Dialect::Shell)?,
            _ => {
                output.character(character)?;
                index += character.len_utf8();
            }
        }
    }
    Err(unclosed(start..start + 2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_has_quotes_only_if_necessary() {
        // The value is the output of the module `csv` in Python 3.15.
        assert_eq!(escape_cell("a,\"b\"\nc"), "\"a,\"\"b\"\"\nc\"");
        assert_eq!(escape_cell("a b"), "a b");
        assert_eq!(escape_cell(" a"), "\" a\"");
        assert_eq!(
            unescape_cell("\"a,\"\"b\"\"\nc\"\r\n").unwrap(),
            "a,\"b\"\nc"
        );
        assert_eq!(unescape_cell("a b\n").unwrap(), "a b");
        assert_eq!(unescape_cell("\"\"").unwrap(), "");
        assert_eq!(unescape_cell("\"a\",b").unwrap_err().place, Some(3..5));
        assert_eq!(unescape_cell("\"a").unwrap_err().place, Some(0..1));
    }

    #[test]
    fn sql_doubles_the_quotation_mark() {
        assert_eq!(escape_sql("it's", true), "'it''s'");
        assert_eq!(escape_sql("it's", false), "it''s");
        assert_eq!(unescape_sql(" 'it''s' ").unwrap(), "it's");
        assert_eq!(unescape_sql("it''s").unwrap(), "it's");
        assert_eq!(unescape_sql("'a' OR 'b'").unwrap_err().place, Some(3..10));
        assert_eq!(unescape_sql("'a''").unwrap_err().place, Some(0..1));
    }

    #[test]
    fn powershell_has_five_quotation_marks() {
        assert_eq!(escape_powershell("it's ’a’ $x"), "'it''s ’’a’’ $x'");
        assert_eq!(
            unescape_powershell("'it''s ’’a’’ $x'").unwrap(),
            "it's ’a’ $x"
        );
        assert_eq!(
            unescape_powershell("\"a`tb\"\"`u{1F9F0}`$\"").unwrap(),
            "a\tb\"🧰$"
        );
        assert_eq!(unescape_powershell("a` b").unwrap(), "a b");
        assert_eq!(unescape_powershell("‘a").unwrap_err().place, Some(0..3));
        assert_eq!(
            unescape_powershell("\"`u{zz}\"").unwrap_err().place,
            Some(1..7)
        );
        assert_eq!(unescape_powershell("`u{41").unwrap_err().place, Some(0..5));
        assert!(unescape_powershell("a`").is_err());
        assert!(unescape_powershell("\"a\" b").is_err());
    }

    #[test]
    fn a_shell_reads_the_argument_again() {
        assert_eq!(
            escape_shell("it's $HOME", true).unwrap(),
            "'it'\\''s $HOME'"
        );
        assert_eq!(
            escape_shell("it's $HOME", false).unwrap(),
            "it\\'s\\ \\$HOME"
        );
        assert_eq!(escape_shell("", false).unwrap(), "''");
        assert_eq!(escape_shell("a\0", true).unwrap_err().place, Some(1..2));
        for text in ["it's $HOME", "~/a*\nb\\\"値\"", "#a=b;c|d&e", "\\\\'"] {
            for has_quotes in [true, false] {
                let escaped = escape_shell(text, has_quotes).unwrap();
                assert_eq!(unescape_shell(&escaped).unwrap(), text);
                // The shell of the system must read the same text.
                let output = std::process::Command::new("/bin/sh")
                    .args(["-c", &format!("printf %s {escaped}")])
                    .output()
                    .unwrap();
                assert_eq!(String::from_utf8(output.stdout).unwrap(), text);
            }
        }
    }

    #[test]
    fn a_shell_has_several_quotation_marks() {
        // The values are the output of `shlex.split` in Python 3.15 and of zsh. The
        // backslash of an unknown escape stays in bash, but not in zsh.
        let read = |text: &str| unescape_shell(text).unwrap();
        assert_eq!(read(r#"'it'\''s $HOME'"#), "it's $HOME");
        assert_eq!(read(r"a\ b"), "a b");
        assert_eq!(read(r#""q \" \$x \n""#), "q \" $x \\n");
        assert_eq!(read(r"$'a\tb\x41\u3042\'\101\q'"), "a\tbAあ'A\\q");
        assert_eq!(read("a\\\nb"), "ab");
        let place = |text: &str| unescape_shell(text).unwrap_err().place;
        assert_eq!(place("a 'b"), Some(2..3));
        assert_eq!(place("a \"b\\\""), Some(2..3));
        assert_eq!(place("$'a\\'"), Some(0..2));
        assert_eq!(place("a\\"), Some(1..2));
    }
}
