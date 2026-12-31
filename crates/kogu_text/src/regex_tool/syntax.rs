//! A description of a regular expression in English.
//!
//! The parser accepts the syntax of both engines. It runs only after an engine accepted
//! the pattern, so it needs no errors. It keeps an unknown part as text.

use std::iter::Peekable;
use std::str::CharIndices;

use super::{escape, pattern::Flags};

/// The deepest nesting that the parser reads. The engines have similar limits.
const DEPTH_LIMIT: usize = 200;

/// The meaning of `$` without the flag for lines.
const TEXT_END: &str = "The end of the text";

/// How often a part of a pattern can occur.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Repeat {
    minimum: u32,
    /// `None` means that there is no limit.
    maximum: Option<u32>,
    /// Whether the engine can try fewer or more repetitions later.
    is_flexible: bool,
}

/// A part of a pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    /// What the part means.
    pub phrase: String,
    /// The part in the pattern.
    pub source: String,
    pub children: Vec<Node>,
    kind: Kind,
    repeat: Option<Repeat>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// A character that joins its neighbors to a text.
    Character(char),
    /// A part without a character, such as the start of a line.
    Place,
    /// Any other part without children.
    Other,
    /// The children follow each other.
    Sequence,
    /// One of the children matches.
    Choice,
    /// A part that the engine does not divide again.
    Atomic,
}

impl Node {
    fn new(kind: Kind, phrase: impl Into<String>, source: &str) -> Self {
        Self {
            phrase: phrase.into(),
            source: source.to_owned(),
            children: Vec::new(),
            kind,
            repeat: None,
        }
    }

    /// Whether the part is a `$` that matches only at the end of the text.
    fn is_text_end(&self) -> bool {
        self.kind == Kind::Place
            && self.source.starts_with('$')
            && self.phrase.starts_with(TEXT_END)
    }

    fn with(mut self, children: Vec<Self>) -> Self {
        self.children = children;
        self
    }
}

/// Returns the parts of a pattern in their order.
pub fn parse(pattern: &str, flags: Flags, has_possessive: bool) -> Vec<Node> {
    let mut parser = Parser {
        pattern,
        characters: pattern.char_indices().peekable(),
        flags,
        has_possessive,
        group_count: 0,
        depth: 0,
    };
    let mut nodes = parser.alternatives();
    // The engine accepted the pattern, so a rest means that the parser does not know a
    // part.
    let rest = &pattern[parser.position()..];
    if !rest.is_empty() {
        nodes.push(Node::new(Kind::Other, "Other parts", rest));
    }
    nodes
}

/// Returns the first part whose repetitions can match the same text in many ways, such as
/// `(a+)+`. An engine with backtracking tries all of them.
pub fn find_ambiguous(nodes: &[Node]) -> Option<&Node> {
    nodes.iter().find_map(|node| {
        let is_unlimited = node
            .repeat
            .is_some_and(|repeat| repeat.is_flexible && repeat.maximum.is_none());
        if is_unlimited && has_loose_path(node) {
            return Some(node);
        }
        find_ambiguous(&node.children)
    })
}

/// Returns sentences about the parts that have another meaning in other languages. Each
/// kind of difference occurs only once.
pub fn differences(nodes: &[Node], has_line_end: bool) -> Vec<String> {
    let find = |is_wanted: &dyn Fn(&Node) -> bool| find_node(nodes, is_wanted);
    let has_escape = |letter: char| {
        find(&|node| match node.source.strip_prefix('[') {
            Some(content) => escape::contains_escape(content, letter),
            None => node
                .source
                .starts_with(['\\', letter].iter().collect::<String>().as_str()),
        })
        .is_some()
    };
    let mut sentences = Vec::new();
    if has_escape('h') {
        sentences.push(
            "In PCRE and Java, \\h matches a horizontal space. The engine reads a hexadecimal \
             digit."
                .to_owned(),
        );
    }
    if has_escape('H') {
        sentences.push(
            "In PCRE and Java, \\H matches all characters except horizontal spaces. The engine \
             excludes hexadecimal digits."
                .to_owned(),
        );
    }
    if has_line_end && find(&|node| node.is_text_end()).is_some() {
        sentences.push(
            "In PCRE, Java, .NET, and Python, $ also matches before the last line end of the \
             text. The engine matches only the end of the text."
                .to_owned(),
        );
    }
    let operation = |node: &Node| escape::set_operation(node.source.strip_prefix('[')?);
    if let Some(node) = find(&|node| operation(node).is_some())
        && let Some(sign) = operation(node)
    {
        // The source can also contain a repetition after the set.
        let end = 1 + class_length(&node.source[1..]);
        let set = &node.source[..end];
        sentences.push(format!(
            "The engine reads {sign} in the set {set} as an operation between two sets. PCRE \
             and Python read the characters."
        ));
    }
    sentences
}

/// Returns the first part without children that a condition selects.
fn find_node<'a>(nodes: &'a [Node], is_wanted: &dyn Fn(&Node) -> bool) -> Option<&'a Node> {
    nodes.iter().find_map(|node| {
        if node.children.is_empty() && is_wanted(node) {
            Some(node)
        } else {
            find_node(&node.children, is_wanted)
        }
    })
}

/// Returns whether a part can match a text of any length in one step.
fn is_loose(node: &Node) -> bool {
    let is_unlimited = node
        .repeat
        .is_some_and(|repeat| repeat.is_flexible && repeat.maximum.is_none());
    is_unlimited || has_loose_path(node)
}

/// Returns whether a group can consist of only one part without a limit.
fn has_loose_path(node: &Node) -> bool {
    let is_optional = |child: &Node| {
        let minimum = child.repeat.map_or(1, |repeat| repeat.minimum);
        minimum == 0 || child.kind == Kind::Place
    };
    match node.kind {
        Kind::Choice => node.children.iter().any(is_loose),
        Kind::Sequence => {
            let mut children = node.children.iter().enumerate();
            children.any(|(index, child)| {
                let mut others = node.children.iter().enumerate();
                is_loose(child) && others.all(|(other, child)| other == index || is_optional(child))
            })
        }
        _ => false,
    }
}

struct Parser<'a> {
    pattern: &'a str,
    characters: Peekable<CharIndices<'a>>,
    flags: Flags,
    /// Whether a `+` after a repetition forbids the engine to try fewer repetitions. In
    /// the other engine, the `+` is one more repetition.
    has_possessive: bool,
    group_count: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn position(&mut self) -> usize {
        let next = self.characters.peek();
        next.map_or(self.pattern.len(), |(index, _)| *index)
    }

    fn peek(&mut self) -> Option<char> {
        self.characters.peek().map(|(_, character)| *character)
    }

    fn next(&mut self) -> Option<char> {
        self.characters.next().map(|(_, character)| character)
    }

    fn rest(&mut self) -> &'a str {
        let position = self.position();
        &self.pattern[position..]
    }

    fn take(&mut self, text: &str) -> bool {
        let is_next = self.rest().starts_with(text);
        if is_next {
            self.skip(text.len());
        }
        is_next
    }

    fn skip(&mut self, bytes: usize) {
        let end = self.position() + bytes;
        while self.position() < end && self.next().is_some() {}
    }

    /// Reads the text up to an end, and skips the end.
    fn until(&mut self, end: &str) -> &'a str {
        let rest = self.rest();
        let length = rest.find(end).unwrap_or(rest.len());
        self.skip(length + end.len());
        &rest[..length]
    }

    /// Reads the parts up to the end of the group.
    fn alternatives(&mut self) -> Vec<Node> {
        let flags = self.flags;
        let mut choices = Vec::new();
        loop {
            let start = self.position();
            let nodes = self.sequence();
            let end = self.position();
            let is_only = choices.is_empty();
            if !self.take("|") {
                if is_only {
                    self.flags = flags;
                    return nodes;
                }
                choices.push((start..end, nodes));
                break;
            }
            choices.push((start..end, nodes));
        }
        self.flags = flags;
        let count = choices.len();
        let start = choices.first().map_or(0, |(range, _)| range.start);
        let end = choices.last().map_or(0, |(range, _)| range.end);
        let choices = choices
            .into_iter()
            .enumerate()
            .map(|(index, (range, nodes))| {
                let source = &self.pattern[range];
                match <[Node; 1]>::try_from(nodes) {
                    Ok([node]) => node,
                    Err(nodes) if nodes.is_empty() => Node::new(Kind::Place, "Nothing", source),
                    Err(nodes) => {
                        let phrase = format!("Alternative {}", index + 1);
                        Node::new(Kind::Sequence, phrase, source).with(nodes)
                    }
                }
            });
        let phrase = format!("One of {count} alternatives");
        let choices = choices.collect();
        vec![Node::new(Kind::Choice, phrase, &self.pattern[start..end]).with(choices)]
    }

    fn sequence(&mut self) -> Vec<Node> {
        let mut nodes = Vec::new();
        while let Some(character) = self.peek() {
            if matches!(character, '|' | ')') {
                break;
            }
            if self.flags.ignores_whitespace {
                if character.is_whitespace() {
                    self.next();
                    continue;
                }
                if character == '#' {
                    let start = self.position();
                    let text = self.until("\n").trim_start_matches('#').trim();
                    let source = self.pattern[start..].lines().next().unwrap_or_default();
                    nodes.push(Node::new(Kind::Place, format!("Comment: {text}"), source));
                    continue;
                }
            }
            let start = self.position();
            let Some(mut node) = self.part() else {
                continue;
            };
            while let Some(repeat) = self.repeat() {
                let phrase = &mut node.phrase;
                phrase.push_str(", ");
                phrase.push_str(&repeat.1);
                // The first repetition decides about the inner ways to match.
                let repeat = repeat.0;
                node.repeat = Some(node.repeat.map_or(repeat, |inner| {
                    Repeat {
                        minimum: inner.minimum.saturating_mul(repeat.minimum),
                        maximum: inner
                            .maximum
                            .zip(repeat.maximum)
                            .map(|(inner, outer)| inner.saturating_mul(outer)),
                        is_flexible: inner.is_flexible && repeat.is_flexible,
                    }
                }));
            }
            let end = self.position();
            node.source = self.pattern[start..end].to_owned();
            nodes.push(node);
        }
        join_characters(nodes)
    }

    /// Reads the number of repetitions after a part.
    fn repeat(&mut self) -> Option<(Repeat, String)> {
        let (minimum, maximum) = match self.peek()? {
            '?' => (0, Some(1)),
            '*' => (0, None),
            '+' => (1, None),
            '{' => return self.counted(),
            _ => return None,
        };
        self.next();
        Some(self.mode(minimum, maximum))
    }

    fn counted(&mut self) -> Option<(Repeat, String)> {
        let rest = self.rest();
        let end = rest.find('}')?;
        let text = &rest[1..end];
        let number = |text: &str| -> Option<Option<u32>> {
            let text = text.trim();
            if text.is_empty() {
                return Some(None);
            }
            text.parse().ok().map(Some)
        };
        let (minimum, maximum) = match text.split_once(',') {
            Some((minimum, maximum)) => (number(minimum)?.unwrap_or(0), number(maximum)?),
            None => {
                let count = number(text)??;
                (count, Some(count))
            }
        };
        self.skip(end + 1);
        Some(self.mode(minimum, maximum))
    }

    fn mode(&mut self, minimum: u32, maximum: Option<u32>) -> (Repeat, String) {
        let mut phrase = match (minimum, maximum) {
            (0, Some(1)) => "optional".to_owned(),
            (0, None) => "zero or more times".to_owned(),
            (1, None) => "one or more times".to_owned(),
            (minimum, None) => format!("{minimum} or more times"),
            (1, Some(1)) => "1 time".to_owned(),
            (minimum, Some(maximum)) if minimum == maximum => format!("{minimum} times"),
            (0, Some(maximum)) => format!("up to {maximum} times"),
            (minimum, Some(maximum)) => format!("{minimum} to {maximum} times"),
        };
        let mut is_flexible = true;
        if self.take("?") {
            phrase.push_str(", as few as possible");
        } else if self.has_possessive && self.take("+") {
            phrase.push_str(", without another try");
            is_flexible = false;
        }
        let repeat = Repeat {
            minimum,
            maximum,
            is_flexible,
        };
        (repeat, phrase)
    }

    /// Reads one part without its repetitions.
    fn part(&mut self) -> Option<Node> {
        let character = self.next()?;
        let is_multiline = self.flags.is_multiline;
        Some(match character {
            '.' if self.flags.dot_matches_newline => Node::new(Kind::Other, "Any character", ""),
            '.' => Node::new(Kind::Other, "Any character except a line feed", ""),
            '^' if is_multiline => Node::new(Kind::Place, "The start of a line", ""),
            '^' => Node::new(Kind::Place, "The start of the text", ""),
            '$' if is_multiline => Node::new(Kind::Place, "The end of a line", ""),
            '$' => Node::new(Kind::Place, TEXT_END, ""),
            '[' => self.class(),
            '(' => return self.group(),
            '\\' => self.escape(),
            character => Node::new(Kind::Character(character), "", ""),
        })
    }

    fn escape(&mut self) -> Node {
        let rest = self.rest();
        let (meaning, length) = escape::read(rest);
        self.skip(length);
        match meaning {
            escape::Meaning::Character(character) => Node::new(Kind::Character(character), "", ""),
            escape::Meaning::Place(phrase) => Node::new(Kind::Place, phrase, ""),
            escape::Meaning::Set(phrase) | escape::Meaning::Other(phrase) => {
                Node::new(Kind::Other, phrase, "")
            }
        }
    }

    /// Reads a set of characters after its `[`.
    fn class(&mut self) -> Node {
        let rest = self.rest();
        let length = class_length(rest);
        self.skip(length);
        let content = rest[..length].strip_suffix(']').unwrap_or(rest);
        Node::new(Kind::Other, escape::describe_class(content), "")
    }

    /// Reads a group after its `(`.
    fn group(&mut self) -> Option<Node> {
        if self.depth >= DEPTH_LIMIT {
            let rest = self.rest();
            self.skip(rest.len());
            return Some(Node::new(Kind::Other, "A deeply nested group", ""));
        }
        let place = |phrase: &str| Some((Kind::Atomic, phrase.to_owned()));
        let flags = self.flags;
        let start = if self.take("?#") {
            let text = self.until(")").trim();
            return Some(Node::new(Kind::Place, format!("Comment: {text}"), ""));
        } else if self.take("?:") {
            Some((Kind::Sequence, "Group without a number".to_owned()))
        } else if self.take("?=") {
            place("Followed by")
        } else if self.take("?!") {
            place("Not followed by")
        } else if self.take("?<=") {
            place("After")
        } else if self.take("?<!") {
            place("Not after")
        } else if self.take("?>") {
            place("Group without another try")
        } else if self.take("?~") {
            place("The longest text without")
        } else if self.take("?P=") {
            let name = self.until(")");
            return Some(Node::new(Kind::Other, escape::same_text(name), ""));
        } else if self.take("*") {
            let verb = self.until(")");
            return Some(Node::new(
                Kind::Place,
                format!("The instruction {verb}"),
                "",
            ));
        } else if self.take("?(") {
            place(&self.condition())
        } else if self.take("?P<") || self.take("?<") {
            let name = self.until(">");
            Some(self.numbered(name))
        } else if self.take("?'") {
            let name = self.until("'");
            Some(self.numbered(name))
        } else if self.take("?") {
            self.inline_flags()
        } else {
            Some(self.numbered(""))
        };
        let Some((kind, phrase)) = start else {
            // The flags apply to the rest of the group around them.
            let phrase = "From here: other flags".to_owned();
            return Some(Node::new(Kind::Place, phrase, ""));
        };
        self.depth += 1;
        let children = self.alternatives();
        self.depth -= 1;
        self.flags = flags;
        self.take(")");
        Some(Node::new(kind, phrase, "").with(children))
    }

    fn numbered(&mut self, name: &str) -> (Kind, String) {
        self.group_count += 1;
        let number = self.group_count;
        let phrase = if name.is_empty() {
            format!("Group {number}")
        } else {
            format!("Group {number}: {name}")
        };
        (Kind::Sequence, phrase)
    }

    /// Reads the condition in `(?(condition)yes|no)`.
    fn condition(&mut self) -> String {
        let rest = self.rest();
        let name = rest.split(')').next().unwrap_or_default();
        let group = name.trim_matches(['<', '>', '\'']);
        if name == "DEFINE" {
            self.skip(name.len() + 1);
            return "Groups for later use".to_owned();
        }
        let is_group = |c: char| c.is_alphanumeric() || c == '_';
        if !group.is_empty() && group.chars().all(is_group) {
            self.skip(name.len() + 1);
            return format!("If group {group} has a match, the first alternative");
        }
        let condition = self.alternatives();
        self.take(")");
        let sources: Vec<_> = condition.iter().map(|node| node.source.as_str()).collect();
        format!("If {} matches, the first alternative", sources.concat())
    }

    /// Reads the flags after `(?`. The result is `None` if the flags have no group.
    fn inline_flags(&mut self) -> Option<(Kind, String)> {
        let mut is_on = true;
        while let Some(character) = self.next() {
            match character {
                'm' => self.flags.is_multiline = is_on,
                's' => self.flags.dot_matches_newline = is_on,
                'x' => self.flags.ignores_whitespace = is_on,
                'i' => self.flags.ignores_case = is_on,
                '-' => is_on = false,
                ':' => return Some((Kind::Sequence, "Group with other flags".to_owned())),
                ')' => return None,
                _ => {}
            }
        }
        None
    }
}

/// Returns the number of bytes up to the end of a set of characters. The text starts
/// after the first `[`, and the result includes the last `]`.
fn class_length(text: &str) -> usize {
    let mut depth = 1;
    let mut is_escaped = false;
    // A `]` at the start is a character of the set.
    let mut is_start = true;
    for (index, character) in text.char_indices() {
        if is_escaped {
            is_escaped = false;
            is_start = false;
            continue;
        }
        match character {
            '\\' => is_escaped = true,
            '^' if is_start => continue,
            '[' => {
                depth += 1;
                is_start = true;
                continue;
            }
            ']' if !is_start => {
                depth -= 1;
                if depth == 0 {
                    return index + 1;
                }
            }
            _ => {}
        }
        is_start = false;
    }
    text.len()
}

/// Joins characters without a repetition to a text.
fn join_characters(nodes: Vec<Node>) -> Vec<Node> {
    let mut joined: Vec<Node> = Vec::with_capacity(nodes.len());
    let mut text = String::new();
    for mut node in nodes {
        let Kind::Character(character) = node.kind else {
            text.clear();
            joined.push(node);
            continue;
        };
        if node.repeat.is_some() {
            text.clear();
            let repeat = std::mem::take(&mut node.phrase);
            node.phrase = format!("{}{repeat}", escape::quote(&character.to_string()));
            node.kind = Kind::Other;
            joined.push(node);
            continue;
        }
        text.push(character);
        let phrase = escape::quote(&text);
        match joined.last_mut() {
            Some(last) if text.chars().nth(1).is_some() => {
                last.source.push_str(&node.source);
                last.phrase = phrase;
            }
            _ => {
                node.phrase = phrase;
                joined.push(node);
            }
        }
    }
    joined
}
