//! HTML without parts that can run code.

use std::{cell::RefCell, collections::BTreeMap, fmt::Write as _, sync::LazyLock};

use ammonia::Builder;
use comrak::{Anchorizer, Node, Options, create_formatter, nodes::NodeValue};
use html5ever::{
    tendril::StrTendril,
    tokenizer::{
        BufferQueue, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
        states::RawKind,
    },
};

// The standard output adds an empty link to each heading, and the link needs a style sheet.
// The formatter writes only the anchor.
create_formatter!(Formatter<Anchorizer>, {
    NodeValue::Heading(ref heading) => |context, node, entering| {
        if entering {
            let anchor = context.user.anchorize(&node.collect_text());
            context.cr()?;
            write!(context, "<h{} id=\"", heading.level)?;
            context.escape(&anchor)?;
            context.write_str("\">")?;
        } else {
            writeln!(context, "</h{}>", heading.level)?;
        }
    },
});

/// Returns the HTML of a document. The HTML can contain dangerous parts.
///
/// # Errors
///
/// Returns the error of the formatter.
pub fn format(root: Node<'_>, options: &Options<'_>) -> Result<String, std::fmt::Error> {
    let mut html = String::new();
    Formatter::format_document(root, options, &mut html, Anchorizer::new())?;
    Ok(html)
}

/// The rules for the HTML. The library contains the lists of the safe elements and of the
/// safe attributes. The additions are the output of the Markdown parser.
static BUILDER: LazyLock<Builder<'static>> = LazyLock::new(|| {
    let mut builder = Builder::default();
    builder
        .add_tags(["input", "section"])
        // A check box is the only field in Markdown.
        .add_tag_attribute_values("input", "type", ["checkbox"])
        .add_tag_attributes("input", ["checked", "disabled"])
        .add_generic_attributes(["align", "aria-hidden", "aria-label", "class", "dir", "id"])
        .add_generic_attribute_prefixes(["data-footnote"])
        .add_tag_attributes("details", ["open"])
        .strip_comments(false)
        .link_rel(None);
    builder
});

/// The largest number of elements inside each other. The time for the HTML grows with the
/// square of the depth. A browser also has a limit, and 512 is the limit of Chrome.
pub const DEPTH_LIMIT: usize = 512;
/// The elements that end without an end tag.
const WITHOUT_END: &[&str] = &[
    "area", "base", "br", "col", "dd", "dt", "embed", "hr", "img", "input", "li", "link", "meta",
    "option", "p", "param", "source", "tbody", "td", "tfoot", "th", "thead", "tr", "track", "wbr",
];

/// Returns the safe HTML, and the names of the removed parts, such as `<script>` and
/// `onclick`.
///
/// # Errors
///
/// Returns [`TooDeep`] if the HTML has more than [`DEPTH_LIMIT`] elements inside each
/// other.
pub fn clean(html: &str) -> Result<(String, Vec<String>), TooDeep> {
    let before = Tags::read(html);
    if before.deepest > DEPTH_LIMIT {
        return Err(TooDeep);
    }
    let cleaned = BUILDER.clean(html).to_string();
    let after = Tags::read(&cleaned);
    let mut removed = Vec::new();
    let mut attributes = Vec::new();
    for (tag, tag_before) in &before.by_name {
        let nothing = Tag::default();
        let tag_after = after.by_name.get(tag).unwrap_or(&nothing);
        if tag_after.count < tag_before.count {
            removed.push(format!("<{tag}>"));
        }
        if tag_after.count == 0 {
            continue;
        }
        for (attribute, count) in &tag_before.attributes {
            let is_removed = tag_after.attributes.get(attribute).unwrap_or(&0) < count;
            if is_removed && !attributes.contains(attribute) {
                attributes.push(attribute.clone());
            }
        }
    }
    removed.extend(attributes);
    Ok((cleaned, removed))
}

/// The HTML has too many elements inside each other.
#[derive(Debug)]
pub struct TooDeep;

/// The number of elements with a name.
#[derive(Debug, Default)]
struct Tag {
    count: usize,
    /// The number of elements without their end tag.
    open: usize,
    attributes: BTreeMap<String, usize>,
}

#[derive(Debug, Default)]
struct Tags {
    by_name: BTreeMap<String, Tag>,
    /// The number of open elements.
    depth: usize,
    deepest: usize,
}

impl Tags {
    fn read(html: &str) -> Self {
        let sink = Counter::default();
        let tokenizer = Tokenizer::new(sink, TokenizerOpts::default());
        let input = BufferQueue::default();
        input.push_back(StrTendril::from_slice(html));
        // The counter never stops the tokenizer, so one call reads the complete text.
        let _ = tokenizer.feed(&input);
        tokenizer.end();
        tokenizer.sink.0.into_inner()
    }
}

/// Counts the elements and the attributes.
#[derive(Default)]
struct Counter(RefCell<Tags>);

impl TokenSink for Counter {
    type Handle = ();

    fn process_token(&self, token: Token, _: u64) -> TokenSinkResult<()> {
        let Token::TagToken(tag) = token else {
            return TokenSinkResult::Continue;
        };
        let mut tags = self.0.borrow_mut();
        let tags = &mut *tags;
        if tag.kind == TagKind::EndTag {
            let entry = tags.by_name.get_mut(&*tag.name);
            if let Some(entry) = entry.filter(|entry| entry.open > 0) {
                entry.open -= 1;
                tags.depth -= 1;
            }
            return TokenSinkResult::Continue;
        }
        let entry = tags.by_name.entry(tag.name.to_string()).or_default();
        entry.count += 1;
        if !WITHOUT_END.contains(&&*tag.name) {
            entry.open += 1;
            tags.depth += 1;
            tags.deepest = tags.deepest.max(tags.depth);
        }
        for attribute in &tag.attrs {
            let name = attribute.name.local.to_string();
            *entry.attributes.entry(name).or_default() += 1;
        }
        // The content of the elements is text.
        match &*tag.name {
            "script" => TokenSinkResult::RawData(RawKind::ScriptData),
            "style" | "iframe" | "noembed" | "noframes" | "xmp" => {
                TokenSinkResult::RawData(RawKind::Rawtext)
            }
            "textarea" | "title" => TokenSinkResult::RawData(RawKind::Rcdata),
            _ => TokenSinkResult::Continue,
        }
    }
}
