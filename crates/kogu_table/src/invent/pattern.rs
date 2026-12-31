//! Creates texts that match a regular expression.

use kogu_tool::{Problem, format};
use regex_syntax::{
    ParserBuilder,
    hir::{Class, Hir, HirKind, Look},
};

use super::random::Random;

/// The longest text, in characters.
const LONGEST_TEXT: usize = 1000;
/// The most steps for one text. A repetition can contain an empty text.
const MOST_STEPS: usize = 10_000;
/// The deepest group in an expression. The generator calls itself for each group.
const DEEPEST_GROUP: u32 = 50;
/// The most repetitions above the minimum for `*`, `+`, and `{2,}`.
const EXTRA_REPEATS: u32 = 8;
/// The visible characters of ASCII. A class such as `\d` or `.` gives only such
/// characters if it contains one.
const VISIBLE: (char, char) = (' ', '~');

/// A regular expression that creates texts.
#[derive(Clone, Debug)]
pub(super) struct Pattern(Hir);

impl Pattern {
    /// Reads an expression.
    ///
    /// # Errors
    ///
    /// Returns a problem if the expression is not valid, or if it creates long texts.
    pub fn parse(text: &str) -> Result<Self, Problem> {
        let mut parser = ParserBuilder::new().nest_limit(DEEPEST_GROUP).build();
        let expression = parser.parse(text).map_err(|error| {
            let reason = match &error {
                regex_syntax::Error::Parse(error) => error.kind().to_string(),
                regex_syntax::Error::Translate(error) => error.kind().to_string(),
                _ => "it has a wrong form".to_owned(),
            };
            Problem::new(format!("The pattern {text} is not valid: {reason}."))
                .hint("Correct the pattern, such as [A-Z]{3}-\\d{4}.")
        })?;
        let properties = expression.properties();
        let is_known = |look: &Look| matches!(look, Look::Start | Look::End);
        if !properties.look_set().iter().all(|look| is_known(&look)) {
            return Err(Problem::new(format!(
                "The pattern {text} contains a word boundary or the start of a line."
            ))
            .hint("Use only ^ and $ for the ends of the text."));
        }
        if properties.minimum_len().is_none() {
            return Err(Problem::new(format!("No text matches the pattern {text}."))
                .hint("Correct the pattern, such as [A-Z]{3}-\\d{4}."));
        }
        let pattern = Self(expression);
        // A long text is a property of the pattern in nearly all cases.
        pattern.create(&mut Random::new("", 0, 0))?;
        Ok(pattern)
    }

    /// Creates a text.
    ///
    /// # Errors
    ///
    /// Returns a problem if the text is too long.
    pub fn create(&self, random: &mut Random) -> Result<String, Problem> {
        let mut text = Output::default();
        if text.write(&self.0, random) && text.length <= LONGEST_TEXT {
            return Ok(text.text);
        }
        let limit = format::number(LONGEST_TEXT as u64);
        Err(Problem::new(format!(
            "The pattern creates a text with more than {limit} characters."
        ))
        .hint("Use smaller numbers in the repetitions."))
    }
}

#[derive(Default)]
struct Output {
    text: String,
    length: usize,
    steps: usize,
}

impl Output {
    /// Adds a text for the expression. The function returns `false` after the limit.
    fn write(&mut self, expression: &Hir, random: &mut Random) -> bool {
        self.steps += 1;
        if self.steps > MOST_STEPS || self.length > LONGEST_TEXT {
            return false;
        }
        match expression.kind() {
            HirKind::Empty | HirKind::Look(_) => true,
            HirKind::Literal(literal) => {
                // The parser accepts only expressions for valid UTF-8.
                let text = String::from_utf8_lossy(&literal.0);
                self.length += text.chars().count();
                self.text.push_str(&text);
                true
            }
            HirKind::Class(class) => {
                self.length += 1;
                self.text.extend(pick(class, random));
                true
            }
            HirKind::Repetition(repetition) => {
                let low = repetition.min;
                let high = repetition.max.unwrap_or(low.saturating_add(EXTRA_REPEATS));
                let count = random.between(i64::from(low), i64::from(high));
                (0..count).all(|_| self.write(&repetition.sub, random))
            }
            HirKind::Capture(capture) => self.write(&capture.sub, random),
            HirKind::Concat(parts) => parts.iter().all(|part| self.write(part, random)),
            HirKind::Alternation(parts) => {
                let index = random.index(parts.len());
                parts.get(index).is_none_or(|part| self.write(part, random))
            }
        }
    }
}

/// Selects a character of the class.
fn pick(class: &Class, random: &mut Random) -> Option<char> {
    let ranges: Vec<(char, char)> = match class {
        Class::Unicode(class) => {
            let ranges = class.ranges().iter();
            ranges.map(|range| (range.start(), range.end())).collect()
        }
        Class::Bytes(class) => {
            let ranges = class.ranges().iter();
            let characters = ranges.map(|range| (range.start().into(), range.end().into()));
            characters.collect()
        }
    };
    let visible = ranges
        .iter()
        .map(|(start, end)| (*start.max(&VISIBLE.0), *end.min(&VISIBLE.1)))
        .filter(|(start, end)| start <= end)
        .collect::<Vec<_>>();
    let ranges = if visible.is_empty() { ranges } else { visible };
    let size = |(start, end): &(char, char)| u64::from(*end) - u64::from(*start) + 1;
    let mut index = random.below(ranges.iter().map(size).sum());
    for range in &ranges {
        if index < size(range) {
            let code = u32::try_from(u64::from(range.0) + index).ok()?;
            // A range can contain the surrogates, and they are no characters.
            return Some(char::from_u32(code).unwrap_or(range.0));
        }
        index -= size(range);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(pattern: &str) -> Vec<String> {
        let pattern = Pattern::parse(pattern).unwrap();
        let create = |row| pattern.create(&mut Random::new("a", row, 0)).unwrap();
        (0..200).map(create).collect()
    }

    #[test]
    fn each_text_matches_the_pattern() {
        for text in texts(r"^[A-Z]{3}-\d{4}$") {
            let (letters, digits) = text.split_once('-').unwrap();
            assert!(letters.len() == 3 && letters.bytes().all(|byte| byte.is_ascii_uppercase()));
            assert!(digits.len() == 4 && digits.bytes().all(|byte| byte.is_ascii_digit()));
        }
        let choices = texts("(red|green)?x+");
        assert!(choices.iter().any(|text| text.starts_with("red")));
        assert!(choices.iter().any(|text| text.starts_with("green")));
        assert!(choices.iter().any(|text| text.starts_with('x')));
        assert!(choices.iter().all(|text| (1..=14).contains(&text.len())));
        for text in texts("[あ-ん]値") {
            let mut characters = text.chars();
            assert!(('あ'..='ん').contains(&characters.next().unwrap()));
            assert_eq!(characters.next(), Some('値'));
        }
        for text in texts(r".\w[^a]\s") {
            assert!(
                text.is_ascii() && text.len() == 4 && text.ends_with(' '),
                "{text:?}"
            );
        }
    }

    #[test]
    fn a_wrong_or_large_pattern_is_a_problem() {
        for text in [
            "[a",
            "(",
            "a{2,1}",
            r"\bword",
            "(?m)^a",
            "[a&&b]",
            "a{2000}",
            "(a{100}){100}",
            "(a|){4000000000}",
            r"\q",
        ] {
            assert!(Pattern::parse(text).is_err(), "{text}");
        }
        assert!(Pattern::parse(&"(".repeat(10_000)).is_err());
        let problem = Pattern::parse("[a").unwrap_err();
        assert_eq!(
            problem.message,
            "The pattern [a is not valid: unclosed character class."
        );
        assert_eq!(texts("")[0], "");
        texts(r"[\x{D000}-\x{F000}]");
    }
}
