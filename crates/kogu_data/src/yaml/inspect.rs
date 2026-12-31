//! Measures and sorts a YAML tree without a copy of the values of its aliases.

use std::collections::HashSet;

use super::tree::{Content, Item, Stream};
use crate::value::{Duplicate, Size};

/// Counts the keys, the values, and the levels of all documents, and collects the keys that
/// occur again in the same map. An alias is one value.
pub fn inspect(stream: &Stream) -> (Size, Vec<Duplicate>) {
    let mut size = Size::default();
    let mut duplicates = Vec::new();
    for document in &stream.documents {
        count(&document.root, 0, &mut size, &mut duplicates);
    }
    (size, duplicates)
}

fn count(item: &Item, level: usize, size: &mut Size, duplicates: &mut Vec<Duplicate>) {
    match &item.content {
        Content::Scalar { .. } | Content::Alias(_) => size.values += 1,
        Content::List { items, .. } => {
            size.depth = size.depth.max(level + 1);
            for item in items {
                count(item, level + 1, size, duplicates);
            }
        }
        Content::Map { entries, .. } => {
            size.depth = size.depth.max(level + 1);
            size.keys += entries.len();
            let mut known = HashSet::new();
            for (key, value) in entries {
                if let Content::Scalar { value: name, .. } = &key.content
                    && !known.insert(name.as_str())
                {
                    duplicates.push(Duplicate {
                        key: name.clone(),
                        span: key.span.clone(),
                    });
                }
                count(value, level + 1, size, duplicates);
            }
        }
    }
}

/// Sorts the keys of all documents. A document with an alias keeps its order, because an
/// alias must stay behind its anchor. Returns whether all documents are sorted.
pub fn sort(stream: &mut Stream) -> bool {
    let mut is_sorted = true;
    for document in &mut stream.documents {
        if has_alias(&document.root) {
            is_sorted = false;
        } else {
            sort_item(&mut document.root);
        }
    }
    is_sorted
}

fn has_alias(item: &Item) -> bool {
    match &item.content {
        Content::Alias(_) => true,
        Content::Scalar { .. } => false,
        Content::List { items, .. } => items.iter().any(has_alias),
        Content::Map { entries, .. } => entries
            .iter()
            .any(|(key, value)| has_alias(key) || has_alias(value)),
    }
}

fn sort_item(item: &mut Item) {
    match &mut item.content {
        Content::List { items, .. } => items.iter_mut().for_each(sort_item),
        Content::Map { entries, .. } => {
            entries.sort_by(|(a, _), (b, _)| name(a).cmp(name(b)));
            for (_, value) in entries {
                sort_item(value);
            }
        }
        _ => {}
    }
}

/// Returns the text of a key. A key that is a list or a map comes first.
fn name(key: &Item) -> &str {
    match &key.content {
        Content::Scalar { value, .. } => value,
        _ => "",
    }
}
