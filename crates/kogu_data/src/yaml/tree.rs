//! Reads YAML into a tree that keeps the comments, the anchors, and the notations.

use std::{borrow::Cow, collections::HashMap, ops::Range};

use granit_parser::{Event, Options, Parser, Placement, ScalarStyle, Span, StructureStyle, Tag};
use kogu_tool::{Control, Problem};

use super::problem::problem;
use crate::value::MAX_DEPTH;

/// The number of comments that the parser keeps while it looks for the next entry. The
/// default of the library is too low for a long license at the start of a file.
const MAX_COMMENTS: usize = 100_000;

/// The documents of a YAML text.
#[derive(Debug)]
pub struct Stream {
    /// The documents. A text without a value has none.
    pub documents: Vec<Document>,
    /// The number of comments.
    pub comments: usize,
}

/// A document.
#[derive(Debug)]
pub struct Document {
    /// The comments before the marker `---`.
    pub head: Vec<Comment>,
    /// The lines that start with a percent sign.
    pub directives: Vec<String>,
    /// Whether the source contains the marker `---`.
    pub is_explicit: bool,
    /// The value.
    pub root: Item,
    /// The comments after the value.
    pub tail: Vec<Comment>,
}

/// A comment on its own line.
#[derive(Clone, Debug)]
pub struct Comment {
    /// The text with the number sign.
    pub text: String,
    /// Whether an empty line is before the comment.
    pub has_gap: bool,
    /// The number of bytes before the comment in its line.
    pub column: usize,
}

/// A value with its presentation.
#[derive(Clone, Debug)]
pub struct Item {
    /// The bytes of the value in the source.
    pub span: Range<usize>,
    /// The comments on the lines before the value.
    pub before: Vec<Comment>,
    /// Whether an empty line is before the value.
    pub has_gap: bool,
    /// The comment on the line of the key or of the dash, before the value.
    pub head: Option<String>,
    /// The comment after the value on the same line.
    pub after: Option<String>,
    /// The anchor.
    pub anchor: Option<Anchor>,
    /// The tag.
    pub tag: Option<Tag>,
    /// The value.
    pub content: Content,
}

/// A name for a value. Two values can have the same name one after the other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Anchor {
    /// The name without its sign.
    pub name: String,
    /// The number of the anchor in the text.
    pub id: usize,
}

/// The value of an [`Item`].
#[derive(Clone, Debug)]
pub enum Content {
    /// A text without its notation.
    Scalar {
        /// The text.
        value: String,
        /// The notation.
        style: Notation,
    },
    /// A reference to an anchor.
    Alias(Anchor),
    /// Values in an order.
    List {
        /// The values.
        items: Vec<Item>,
        /// Whether the source has the values in brackets.
        is_flow: bool,
        /// The comments after the last value.
        tail: Vec<Comment>,
    },
    /// Keys and values.
    Map {
        /// The keys and the values.
        entries: Vec<(Item, Item)>,
        /// Whether the source has the entries in braces.
        is_flow: bool,
        /// The comments after the last entry.
        tail: Vec<Comment>,
    },
}

/// How the source writes a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notation {
    /// Without quotes.
    Plain,
    /// A missing value.
    Missing,
    /// In single quotes.
    Single,
    /// In double quotes.
    Double,
    /// A block that keeps its lines.
    Literal,
    /// A block that joins its lines.
    Folded,
}

impl Item {
    /// Creates a value without comments.
    pub fn new(content: Content, span: Range<usize>) -> Self {
        Self {
            span,
            before: Vec::new(),
            has_gap: false,
            head: None,
            after: None,
            anchor: None,
            tag: None,
            content,
        }
    }
}

/// Reads all documents.
///
/// # Errors
///
/// Returns a problem with the place of the first error.
pub fn read(source: &str, control: &Control) -> Result<Stream, Problem> {
    let mut options = Options::default();
    options.emit_anchor_events = true;
    options.max_buffered_comment_events = MAX_COMMENTS;
    options.flow_nesting_limit = MAX_DEPTH;
    options.block_nesting_limit = MAX_DEPTH;
    let builder = Builder {
        parser: Parser::new_from_str_with_options(source, options),
        source,
        names: HashMap::new(),
        pending: Vec::new(),
        head: None,
        comments: 0,
        depth: 0,
        control,
    };
    builder.stream()
}

struct Builder<'a, T: granit_parser::BorrowedInput<'a>> {
    parser: Parser<'a, T>,
    source: &'a str,
    /// The names of the anchors.
    names: HashMap<usize, String>,
    /// The comments on their own lines before the next value.
    pending: Vec<Comment>,
    /// The comment on the line of the last key or dash.
    head: Option<String>,
    comments: usize,
    depth: usize,
    control: &'a Control,
}

impl<'a, T: granit_parser::BorrowedInput<'a>> Builder<'a, T> {
    fn next(&mut self) -> Result<(Event<'a>, Range<usize>), Problem> {
        match self.parser.next_event() {
            Some(Ok((event, span))) => Ok((event, bytes(span))),
            Some(Err(error)) => Err(problem(&error, self.source)),
            None => Ok((Event::stream_end(), self.source.len()..self.source.len())),
        }
    }

    fn peek(&mut self) -> Result<Option<&Event<'a>>, Problem> {
        match self.parser.peek() {
            Some(Ok((event, _))) => Ok(Some(event)),
            Some(Err(error)) => Err(problem(&error, self.source)),
            None => Ok(None),
        }
    }

    fn stream(mut self) -> Result<Stream, Problem> {
        let mut documents: Vec<Document> = Vec::new();
        let mut end = 0;
        loop {
            let (event, span) = self.next()?;
            match event {
                Event::Comment { placement, .. } => self.comment(placement, span),
                Event::DocumentStart { explicit, .. } => {
                    let between = self.source.get(end..span.start).unwrap_or_default();
                    let directives = between.lines().filter(|line| line.starts_with('%'));
                    let directives = directives.map(|line| line.trim_end().to_owned()).collect();
                    let head = self.take_comments();
                    let root = self.item(false)?;
                    end = self.document_end()?;
                    documents.push(Document {
                        head,
                        directives,
                        is_explicit: explicit,
                        root,
                        tail: self.take_comments(),
                    });
                }
                Event::StreamEnd { .. } => break,
                _ => {}
            }
        }
        let rest = self.take_comments();
        if let Some(document) = documents.last_mut() {
            document.tail.extend(rest);
        }
        Ok(Stream {
            documents,
            comments: self.comments,
        })
    }

    /// Reads to the end of a document, and returns the last byte.
    fn document_end(&mut self) -> Result<usize, Problem> {
        loop {
            let (event, span) = self.next()?;
            match event {
                Event::Comment { placement, .. } => self.comment(placement, span),
                Event::DocumentEnd { .. } | Event::StreamEnd { .. } => return Ok(span.end),
                _ => {}
            }
        }
    }

    fn comment(&mut self, placement: Placement, span: Range<usize>) {
        self.comments += 1;
        let text = self.source.get(span.clone()).unwrap_or_default();
        let text = text.trim_end().to_owned();
        if placement == Placement::Right && self.pending.is_empty() && self.head.is_none() {
            self.head = Some(text);
        } else {
            self.pending.push(Comment {
                text,
                has_gap: self.has_gap(span.start),
                column: self.column(span.start),
            });
        }
    }

    fn take_comments(&mut self) -> Vec<Comment> {
        let head = self.head.take().map(|text| Comment {
            text,
            has_gap: false,
            column: usize::MAX,
        });
        head.into_iter().chain(self.pending.drain(..)).collect()
    }

    /// Returns the comments at the end of a list or of a map. A comment that starts before
    /// the column of the entries belongs to a value further out.
    fn take_tail(&mut self, is_flow: bool, start: usize) -> Vec<Comment> {
        let mut comments = self.take_comments();
        if !is_flow {
            let column = self.column(start);
            let is_outside = |comment: &Comment| comment.column < column;
            let end = comments.iter().position(is_outside);
            self.pending = comments.split_off(end.unwrap_or(comments.len()));
        }
        comments
    }

    /// Returns the number of bytes before a position in its line.
    fn column(&self, start: usize) -> usize {
        let before = self.source.get(..start).unwrap_or_default();
        before.len() - before.rfind('\n').map_or(0, |line| line + 1)
    }

    /// Returns the comment after a value on the same line.
    fn right_comment(&mut self) -> Result<Option<String>, Problem> {
        let is_right = matches!(
            self.peek()?,
            Some(Event::Comment {
                placement: Placement::Right,
                ..
            })
        );
        if !is_right {
            return Ok(None);
        }
        let (_, span) = self.next()?;
        self.comments += 1;
        Ok(self.source.get(span).map(|text| text.trim_end().to_owned()))
    }

    /// Returns whether an empty line is before the line with the byte.
    fn has_gap(&self, start: usize) -> bool {
        let before = self.source.get(..start).unwrap_or_default();
        let Some((before, _)) = before.rsplit_once('\n') else {
            return false;
        };
        let line = before.rsplit_once('\n').map_or(before, |(_, line)| line);
        line.trim().is_empty() && !before.is_empty()
    }

    fn item(&mut self, is_key: bool) -> Result<Item, Problem> {
        self.control.check()?;
        let (event, span) = loop {
            match self.next()? {
                (Event::Comment { placement, .. }, span) => self.comment(placement, span),
                node => break node,
            }
        };
        // A key has no line of its own before its text, so the comment gets a line.
        let head = if is_key { None } else { self.head.take() };
        let before = self.take_comments();
        let has_gap = self.has_gap(span.start);
        let anchor = self.anchor()?;
        let tag = event.tag().cloned();
        let mut span = span;
        let (content, is_open) = match event {
            Event::Scalar { value, style, .. } => (scalar(value, style), true),
            Event::Alias { anchor_id, .. } => {
                let name = self.names.get(&anchor_id).cloned().unwrap_or_default();
                let id = anchor_id;
                (Content::Alias(Anchor { name, id }), true)
            }
            Event::SequenceStart { style, .. } => {
                let is_flow = style == StructureStyle::Flow;
                (self.list(is_flow, &mut span)?, is_flow)
            }
            Event::MappingStart { style, .. } => {
                let is_flow = style == StructureStyle::Flow;
                (self.map(is_flow, &mut span)?, is_flow)
            }
            _ => {
                let message = "The YAML ends before a value.";
                return Err(Problem::new(message).hint("Add the value.").at(span));
            }
        };
        let after = if is_open && !is_key {
            self.right_comment()?
        } else {
            None
        };
        Ok(Item {
            span,
            before,
            has_gap,
            head,
            after,
            anchor,
            tag,
            content,
        })
    }

    /// Reads the name of the anchor on the last value.
    fn anchor(&mut self) -> Result<Option<Anchor>, Problem> {
        if !matches!(self.peek()?, Some(Event::Anchor { .. })) {
            return Ok(None);
        }
        let (
            Event::Anchor {
                anchor_id: id,
                name,
                ..
            },
            _,
        ) = self.next()?
        else {
            return Ok(None);
        };
        let name = name.into_owned();
        self.names.insert(id, name.clone());
        Ok(Some(Anchor { name, id }))
    }

    /// Reads the comments before an entry. Returns whether the list or the map ends.
    fn is_end(&mut self) -> Result<bool, Problem> {
        loop {
            match self.peek()? {
                Some(Event::Comment { .. }) => {
                    if let (Event::Comment { placement, .. }, span) = self.next()? {
                        self.comment(placement, span);
                    }
                }
                Some(event) => {
                    return Ok(matches!(
                        event,
                        Event::SequenceEnd { .. }
                            | Event::MappingEnd { .. }
                            | Event::StreamEnd { .. }
                    ));
                }
                None => return Ok(true),
            }
        }
    }

    fn enter(&mut self, place: &Range<usize>) -> Result<(), Problem> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            let message = format!("The content has more than {MAX_DEPTH} levels.");
            return Err(Problem::new(message)
                .hint("Use a part of the content.")
                .at(place.clone()));
        }
        Ok(())
    }

    fn list(&mut self, is_flow: bool, span: &mut Range<usize>) -> Result<Content, Problem> {
        self.enter(span)?;
        let mut items = Vec::new();
        while !self.is_end()? {
            items.push(self.item(false)?);
        }
        let last = items.last().map_or(span.end, |item: &Item| item.span.end);
        span.end = self.leave(is_flow, last)?;
        Ok(Content::List {
            items,
            is_flow,
            tail: self.take_tail(is_flow, span.start),
        })
    }

    fn map(&mut self, is_flow: bool, span: &mut Range<usize>) -> Result<Content, Problem> {
        self.enter(span)?;
        let mut entries = Vec::new();
        while !self.is_end()? {
            entries.push((self.item(true)?, self.item(false)?));
        }
        let last = entries
            .last()
            .map_or(span.end, |(_, value): &(Item, Item)| value.span.end);
        span.end = self.leave(is_flow, last)?;
        Ok(Content::Map {
            entries,
            is_flow,
            tail: self.take_tail(is_flow, span.start),
        })
    }

    /// Reads the end of a list or of a map, and returns the last byte.
    fn leave(&mut self, is_flow: bool, last: usize) -> Result<usize, Problem> {
        self.depth -= 1;
        let (_, span) = self.next()?;
        Ok(if is_flow { span.end } else { last })
    }
}

fn scalar(value: Cow<'_, str>, style: ScalarStyle) -> Content {
    let style = match style {
        ScalarStyle::Plain { implicit: true, .. } => Notation::Missing,
        ScalarStyle::SingleQuoted { .. } => Notation::Single,
        ScalarStyle::DoubleQuoted { .. } => Notation::Double,
        ScalarStyle::Literal { .. } => Notation::Literal,
        ScalarStyle::Folded { .. } => Notation::Folded,
        _ => Notation::Plain,
    };
    let value = if style == Notation::Missing {
        String::new()
    } else {
        value.into_owned()
    };
    Content::Scalar { value, style }
}

fn bytes(span: Span) -> Range<usize> {
    span.byte_range().unwrap_or_default()
}
