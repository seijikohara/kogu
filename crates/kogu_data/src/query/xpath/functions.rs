//! The functions of XPath 1.0, section 4.

use std::ops::RangeInclusive;

use kogu_tool::Problem;

use super::{
    super::problem,
    evaluate::{Context, Evaluator},
    parse::Expression,
    value::{NodeId, Value, to_number},
};

/// The highest number of arguments. Only the function concat has no limit of its own.
const MANY: usize = 1_000;

/// A function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Function {
    /// `boolean`
    Boolean,
    /// `ceiling`
    Ceiling,
    /// `concat`
    Concat,
    /// `contains`
    Contains,
    /// `count`
    Count,
    /// `false`
    False,
    /// `floor`
    Floor,
    /// `lang`
    Lang,
    /// `last`
    Last,
    /// `local-name`
    LocalName,
    /// `name`
    Name,
    /// `namespace-uri`
    NamespaceUri,
    /// `normalize-space`
    NormalizeSpace,
    /// `not`
    Not,
    /// `number`
    Number,
    /// `position`
    Position,
    /// `round`
    Round,
    /// `starts-with`
    StartsWith,
    /// `string`
    Text,
    /// `string-length`
    TextLength,
    /// `substring`
    Substring,
    /// `substring-after`
    SubstringAfter,
    /// `substring-before`
    SubstringBefore,
    /// `sum`
    Sum,
    /// `translate`
    Translate,
    /// `true`
    True,
}

/// The names with the number of the arguments and a hint for a wrong number.
const FUNCTIONS: &[(&str, Function, RangeInclusive<usize>, &str)] = &[
    ("boolean", Function::Boolean, 1..=1, "Write boolean(value)."),
    (
        "ceiling",
        Function::Ceiling,
        1..=1,
        "Write ceiling(number).",
    ),
    (
        "concat",
        Function::Concat,
        2..=MANY,
        "Write concat(text, text).",
    ),
    (
        "contains",
        Function::Contains,
        2..=2,
        "Write contains(text, part).",
    ),
    ("count", Function::Count, 1..=1, "Write count(nodes)."),
    ("false", Function::False, 0..=0, "Write false()."),
    ("floor", Function::Floor, 1..=1, "Write floor(number)."),
    ("lang", Function::Lang, 1..=1, "Write lang(language)."),
    ("last", Function::Last, 0..=0, "Write last()."),
    (
        "local-name",
        Function::LocalName,
        0..=1,
        "Write local-name() or local-name(node).",
    ),
    ("name", Function::Name, 0..=1, "Write name() or name(node)."),
    (
        "namespace-uri",
        Function::NamespaceUri,
        0..=1,
        "Write namespace-uri() or namespace-uri(node).",
    ),
    (
        "normalize-space",
        Function::NormalizeSpace,
        0..=1,
        "Write normalize-space() or normalize-space(text).",
    ),
    ("not", Function::Not, 1..=1, "Write not(value)."),
    (
        "number",
        Function::Number,
        0..=1,
        "Write number() or number(value).",
    ),
    ("position", Function::Position, 0..=0, "Write position()."),
    ("round", Function::Round, 1..=1, "Write round(number)."),
    (
        "starts-with",
        Function::StartsWith,
        2..=2,
        "Write starts-with(text, part).",
    ),
    (
        "string",
        Function::Text,
        0..=1,
        "Write string() or string(value).",
    ),
    (
        "string-length",
        Function::TextLength,
        0..=1,
        "Write string-length() or string-length(text).",
    ),
    (
        "substring",
        Function::Substring,
        2..=3,
        "Write substring(text, start, length).",
    ),
    (
        "substring-after",
        Function::SubstringAfter,
        2..=2,
        "Write substring-after(text, part).",
    ),
    (
        "substring-before",
        Function::SubstringBefore,
        2..=2,
        "Write substring-before(text, part).",
    ),
    ("sum", Function::Sum, 1..=1, "Write sum(nodes)."),
    (
        "translate",
        Function::Translate,
        3..=3,
        "Write translate(text, characters, replacements).",
    ),
    ("true", Function::True, 0..=0, "Write true()."),
];

impl Function {
    /// Returns the function with a name.
    pub fn from_name(name: &str) -> Option<Self> {
        let entry = FUNCTIONS.iter().find(|(known, ..)| *known == name)?;
        Some(entry.1)
    }

    /// Returns whether the result is a number.
    pub const fn is_number(self) -> bool {
        matches!(
            self,
            Self::Ceiling
                | Self::Count
                | Self::Floor
                | Self::Last
                | Self::Number
                | Self::Position
                | Self::Round
                | Self::Sum
                | Self::TextLength
        )
    }

    /// Returns the permitted numbers of arguments.
    pub fn arguments(self) -> RangeInclusive<usize> {
        self.entry().map_or(0..=0, |entry| entry.2.clone())
    }

    /// Returns the sentence for a wrong number of arguments.
    pub fn hint(self) -> &'static str {
        self.entry().map_or("", |entry| entry.3)
    }

    fn entry(self) -> Option<&'static (&'static str, Self, RangeInclusive<usize>, &'static str)> {
        FUNCTIONS.iter().find(|(_, function, ..)| *function == self)
    }
}

/// Runs a function.
///
/// # Errors
///
/// Returns a problem if an argument must be nodes and is another value, or if the user
/// canceled the tool.
pub fn call(
    evaluator: &Evaluator,
    function: Function,
    arguments: &[Expression],
    context: Context,
) -> Result<Value, Problem> {
    let values: Result<Vec<_>, _> = arguments
        .iter()
        .map(|argument| match function {
            // The truth value needs only the first node.
            Function::Boolean | Function::Not => {
                evaluator.is_true(argument, context).map(Value::Boolean)
            }
            _ => evaluator.evaluate(argument, context),
        })
        .collect();
    let values = values?;
    // A missing argument is the current node.
    let argument = |index: usize| {
        values
            .get(index)
            .cloned()
            .unwrap_or_else(|| Value::Nodes(vec![context.node]))
    };
    let text = |index: usize| evaluator.text(&argument(index));
    let number = |index: usize| evaluator.number(&argument(index));
    Ok(match function {
        Function::True => Value::Boolean(true),
        Function::False => Value::Boolean(false),
        Function::Boolean => Value::Boolean(argument(0).is_true()),
        Function::Not => Value::Boolean(!argument(0).is_true()),
        Function::Last => Value::from(context.size),
        Function::Position => Value::from(context.position),
        Function::Count => Value::from(nodes(&argument(0), function)?.len()),
        Function::Sum => {
            let mut sum = 0.0;
            for node in nodes(&argument(0), function)? {
                sum += to_number(&evaluator.node_text(*node));
            }
            Value::Number(sum)
        }
        Function::Number => Value::Number(number(0)),
        Function::Floor => Value::Number(number(0).floor()),
        Function::Ceiling => Value::Number(number(0).ceil()),
        Function::Round => Value::Number(round(number(0))),
        Function::Name | Function::LocalName | Function::NamespaceUri => {
            let first = nodes(&argument(0), function)?.first().copied();
            Value::Text(first.map_or_else(String::new, |node| name(evaluator, function, node)))
        }
        Function::Lang => Value::Boolean(is_language(evaluator, context.node, &text(0))),
        Function::Text => Value::Text(text(0)),
        Function::Concat => Value::Text(values.iter().map(|value| evaluator.text(value)).collect()),
        Function::Contains => Value::Boolean(text(0).contains(&text(1))),
        Function::StartsWith => Value::Boolean(text(0).starts_with(&text(1))),
        Function::SubstringBefore => {
            let part = text(1);
            let found = text(0)
                .split_once(&part)
                .map(|(before, _)| before.to_owned());
            Value::Text(found.unwrap_or_default())
        }
        Function::SubstringAfter => {
            let part = text(1);
            let found = text(0).split_once(&part).map(|(_, after)| after.to_owned());
            Value::Text(found.unwrap_or_default())
        }
        Function::Substring => {
            let length = values.get(2).map(|value| evaluator.number(value));
            Value::Text(substring(&text(0), number(1), length))
        }
        Function::TextLength => Value::from(text(0).chars().count()),
        Function::NormalizeSpace => {
            let text = text(0);
            let words = text.split([' ', '\t', '\r', '\n']);
            let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
            Value::Text(words.join(" "))
        }
        Function::Translate => Value::Text(translate(&text(0), &text(1), &text(2))),
    })
}

fn nodes(value: &Value, function: Function) -> Result<&[NodeId], Problem> {
    if let Value::Nodes(nodes) = value {
        return Ok(nodes);
    }
    let name = function.entry().map_or("", |entry| entry.0);
    let message = format!("The function {name} needs nodes, not a value.");
    Err(problem(message).hint("Write a path in the brackets of the function."))
}

/// Rounds a number. A half goes to the next higher number.
fn round(number: f64) -> f64 {
    if number.is_finite() && number.fract() != 0.0 {
        (number + 0.5).floor()
    } else {
        number
    }
}

/// Returns a part of a text. The first character has the position 1. The comparisons are
/// also correct for a number that is not finite.
fn substring(text: &str, start: f64, length: Option<f64>) -> String {
    let start = round(start);
    let end = length.map_or(f64::INFINITY, |length| start + round(length));
    let mut position = 0.0;
    text.chars()
        .filter(|_| {
            position += 1.0;
            position >= start && position < end
        })
        .collect()
}

fn translate(text: &str, from: &str, to: &str) -> String {
    let from: Vec<_> = from.chars().collect();
    let to: Vec<_> = to.chars().collect();
    text.chars()
        .filter_map(
            |character| match from.iter().position(|c| *c == character) {
                Some(index) => to.get(index).copied(),
                None => Some(character),
            },
        )
        .collect()
}

fn name(evaluator: &Evaluator, function: Function, node: NodeId) -> String {
    let name = evaluator.name(node).unwrap_or_default();
    let (prefix, local) = name.split_once(':').unwrap_or(("", name));
    match function {
        Function::LocalName => local.to_owned(),
        Function::NamespaceUri => {
            // An attribute without a prefix has no namespace.
            if name.is_empty() || (prefix.is_empty() && node.is_attribute()) {
                return String::new();
            }
            let declaration = if prefix.is_empty() {
                "xmlns".to_owned()
            } else {
                format!("xmlns:{prefix}")
            };
            match prefix {
                "xml" => "http://www.w3.org/XML/1998/namespace".to_owned(),
                _ => evaluator.inherited(node, &declaration).unwrap_or_default(),
            }
        }
        _ => name.to_owned(),
    }
}

/// Returns whether the attribute `xml:lang` has a language or one of its regions.
fn is_language(evaluator: &Evaluator, node: NodeId, language: &str) -> bool {
    let actual = evaluator.inherited(node, "xml:lang").unwrap_or_default();
    let actual = actual.to_lowercase();
    let language = language.to_lowercase();
    actual
        .strip_prefix(&language)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
}
