//! Creates a YAML tree from a value of another format.

use super::{
    scalar,
    tree::{Content, Document, Item, Notation, Stream},
};
use crate::value::{Kind, Node, NotFinite};

/// Creates a text with one document for each value.
pub fn from_nodes(nodes: &[Node]) -> Stream {
    let documents = nodes.iter().map(|node| Document {
        head: Vec::new(),
        directives: Vec::new(),
        is_explicit: false,
        root: item(node),
        tail: Vec::new(),
    });
    Stream {
        documents: documents.collect(),
        comments: 0,
    }
}

fn item(node: &Node) -> Item {
    let content = match &node.kind {
        Kind::Null => plain("null"),
        Kind::Bool(is_true) => plain(if *is_true { "true" } else { "false" }),
        // A reader of YAML 1.1 reads a time without a date as a number with the base 60.
        Kind::Date(time) if !time.contains('-') => text(time),
        Kind::Number(number) | Kind::Date(number) => plain(number),
        Kind::NotFinite(number) => plain(match number {
            NotFinite::Infinity => ".inf",
            NotFinite::NegativeInfinity => "-.inf",
            NotFinite::Nan => ".nan",
        }),
        Kind::Text(text) => self::text(text),
        Kind::List(items) => Content::List {
            items: items.iter().map(item).collect(),
            is_flow: false,
            tail: Vec::new(),
        },
        Kind::Map(members) => Content::Map {
            entries: members
                .iter()
                .map(|member| (Item::new(text(&member.key), 0..0), item(&member.value)))
                .collect(),
            is_flow: false,
            tail: Vec::new(),
        },
    };
    Item::new(content, 0..0)
}

fn plain(text: &str) -> Content {
    Content::Scalar {
        value: text.to_owned(),
        style: Notation::Plain,
    }
}

fn text(text: &str) -> Content {
    let style = if text.contains('\n') {
        Notation::Literal
    } else if scalar::is_plain_text(text, false) {
        Notation::Plain
    } else {
        Notation::Double
    };
    Content::Scalar {
        value: text.to_owned(),
        style,
    }
}
