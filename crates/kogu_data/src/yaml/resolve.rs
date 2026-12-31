//! Resolves the aliases, the merge keys, and the types of a YAML tree.

use std::{collections::HashMap, ops::Range};

use kogu_tool::{Control, Problem};

use super::{
    scalar,
    tree::{Content, Item, Notation},
};
use crate::{
    json,
    output::Style,
    value::{Duplicate, Kind, MAX_DEPTH, Member, Node, collect_duplicates, keep_last_values},
};

/// The highest weight of all aliases in a text. A value has the weight 1, and a text has an
/// additional weight for its length. A short text can otherwise fill the memory, because an
/// alias can refer to a value with other aliases.
const MAX_ALIAS_WEIGHT: usize = 2_000_000;
/// The number of bytes with the weight 1.
const BYTES_PER_WEIGHT: usize = 32;

/// What the values of a YAML text lose without its notation.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Traits {
    /// The keys that occur again in the same map.
    pub duplicates: Vec<Duplicate>,
    /// The number of aliases that became a copy of their value.
    pub aliases: usize,
    /// The number of tags that are not in the core schema.
    pub tags: usize,
    /// The numbers that YAML 1.1 reads with the base 8.
    pub octals: Octals,
}

/// The numbers with a zero at the start, such as `0644`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Octals {
    /// The number of them.
    pub count: usize,
    /// The first one as in the source.
    pub first: String,
}

/// Returns the value of a tree.
///
/// # Errors
///
/// Returns a problem if the aliases expand to too many values, or if a merge key has no map.
pub fn resolve(item: &Item, traits: &mut Traits, control: &Control) -> Result<Node, Problem> {
    let mut resolver = Resolver {
        anchors: HashMap::new(),
        alias_weight: 0,
        traits,
        control,
    };
    Ok(resolver.node(item)?.node)
}

/// A value and how much memory a copy needs.
#[derive(Clone)]
struct Weighted {
    node: Node,
    weight: usize,
    depth: usize,
}

struct Resolver<'a> {
    anchors: HashMap<usize, Weighted>,
    alias_weight: usize,
    traits: &'a mut Traits,
    control: &'a Control,
}

impl Resolver<'_> {
    fn node(&mut self, item: &Item) -> Result<Weighted, Problem> {
        self.control.check()?;
        let mut weight = 1;
        let mut depth = 0;
        let kind = match &item.content {
            Content::Scalar { value, style } => {
                weight += value.len() / BYTES_PER_WEIGHT;
                self.scalar(item, value, *style)
            }
            Content::Alias(anchor) => return self.alias(anchor.id, item),
            Content::List { items, .. } => {
                let mut nodes = Vec::with_capacity(items.len());
                for item in items {
                    let value = self.node(item)?;
                    weight += value.weight;
                    depth = depth.max(value.depth);
                    nodes.push(value.node);
                }
                depth += 1;
                Kind::List(nodes)
            }
            Content::Map { entries, .. } => {
                let mut members = Vec::with_capacity(entries.len());
                let mut merged = Vec::new();
                for (key, value) in entries {
                    let value = self.node(value)?;
                    weight += value.weight + key.span.len() / BYTES_PER_WEIGHT;
                    depth = depth.max(value.depth);
                    if is_merge_key(key) {
                        merged.push((members.len(), merge_values(value.node, &key.span)?));
                    } else {
                        members.push(Member {
                            key: self.key(key)?,
                            key_span: key.span.clone(),
                            value: value.node,
                        });
                    }
                }
                depth += 1;
                collect_duplicates(&members, &mut self.traits.duplicates);
                Kind::Map(merge(members, merged))
            }
        };
        self.count_tag(item);
        let span = item.span.clone();
        let value = Weighted {
            node: Node { kind, span },
            weight,
            depth,
        };
        if depth > MAX_DEPTH {
            return Err(too_deep(&item.span));
        }
        if let Some(anchor) = &item.anchor {
            self.anchors.insert(anchor.id, value.clone());
        }
        Ok(value)
    }

    fn alias(&mut self, id: usize, item: &Item) -> Result<Weighted, Problem> {
        let Some(value) = self.anchors.get(&id) else {
            return Err(Problem::new("The alias is inside the value of its anchor.")
                .hint("Refer to an anchor that ends before the alias.")
                .at(item.span.clone()));
        };
        self.traits.aliases += 1;
        self.alias_weight = self.alias_weight.saturating_add(value.weight);
        if self.alias_weight > MAX_ALIAS_WEIGHT {
            return Err(Problem::new("The aliases expand to too many values.")
                .hint("Format the content to see it with its aliases.")
                .at(item.span.clone()));
        }
        let mut value = value.clone();
        value.node.span = item.span.clone();
        Ok(value)
    }

    fn scalar(&mut self, item: &Item, value: &str, style: Notation) -> Kind {
        let tag = item.tag.as_ref().and_then(|tag| tag.core_suffix());
        let is_plain = matches!(style, Notation::Plain | Notation::Missing);
        let kind = match tag {
            Some("str") => Kind::text(value),
            Some("null") => Kind::Null,
            Some("int" | "float" | "bool") => scalar::resolve(value),
            // Another tag gives the text a type that the other formats do not have.
            _ if is_plain && item.tag.is_none() => scalar::resolve(value),
            _ if style == Notation::Missing => Kind::Null,
            _ => Kind::text(value),
        };
        if matches!(kind, Kind::Number(_)) && scalar::is_old_octal(value) {
            let octals = &mut self.traits.octals;
            if octals.count == 0 {
                value.clone_into(&mut octals.first);
            }
            octals.count += 1;
        }
        kind
    }

    fn count_tag(&mut self, item: &Item) {
        const CORE: &[&str] = &["str", "null", "int", "float", "bool", "seq", "map"];
        if let Some(tag) = &item.tag {
            let is_core = tag.core_suffix().is_some_and(|name| CORE.contains(&name));
            self.traits.tags += usize::from(!is_core && !is_non_specific(tag));
        }
    }

    /// Returns the text of a key. The other formats have only texts as keys.
    fn key(&mut self, item: &Item) -> Result<String, Problem> {
        let node = self.node(item)?.node;
        Ok(match node.kind {
            Kind::Text(text) | Kind::Date(text) | Kind::Number(text) => text,
            Kind::NotFinite(number) => number.name().to_owned(),
            Kind::Null | Kind::Bool(_) | Kind::List(_) | Kind::Map(_) => {
                json::write(&node, Style::Compact).text
            }
        })
    }
}

/// Returns whether a tag is the single sign `!`. It makes a plain value a text.
fn is_non_specific(tag: &granit_parser::Tag) -> bool {
    tag.original() == "!"
}

pub fn too_deep(place: &Range<usize>) -> Problem {
    let message = format!("The content has more than {MAX_DEPTH} levels.");
    Problem::new(message)
        .hint("Use a part of the content.")
        .at(place.clone())
}

fn is_merge_key(item: &Item) -> bool {
    let is_plain = matches!(
        &item.content,
        Content::Scalar { value, style: Notation::Plain } if value == "<<"
    );
    is_plain
        && item
            .tag
            .as_ref()
            .is_none_or(|tag| tag.core_suffix() == Some("merge"))
}

/// Returns the members of the maps after a merge key.
fn merge_values(node: Node, place: &Range<usize>) -> Result<Vec<Member>, Problem> {
    let wrong = || {
        Problem::new("The merge key << needs a map or a list of maps.")
            .hint("Refer to the anchor of a map, or put << into quotes.")
            .at(place.clone())
    };
    match node.kind {
        Kind::Map(members) => Ok(members),
        Kind::List(items) => {
            let mut members = Vec::new();
            for item in items {
                let Kind::Map(more) = item.kind else {
                    return Err(wrong());
                };
                members.extend(more);
            }
            Ok(members)
        }
        _ => Err(wrong()),
    }
}

/// Adds the merged members at the place of their merge key. A key of the map itself has
/// priority, and then the first merged one.
fn merge(members: Vec<Member>, merged: Vec<(usize, Vec<Member>)>) -> Vec<Member> {
    if merged.is_empty() {
        return members;
    }
    let mut known: std::collections::HashSet<String> =
        members.iter().map(|member| member.key.clone()).collect();
    let mut merged = merged.into_iter().peekable();
    let mut result = Vec::new();
    for (index, member) in members.into_iter().map(Some).chain([None]).enumerate() {
        while let Some((_, more)) = merged.next_if(|(place, _)| *place == index) {
            for member in more {
                if known.insert(member.key.clone()) {
                    result.push(member);
                }
            }
        }
        result.extend(member);
    }
    result
}

/// Returns the values of all documents, and what they lose.
///
/// # Errors
///
/// See [`resolve`].
pub fn resolve_all(
    stream: &super::Stream,
    control: &Control,
) -> Result<(Vec<Node>, Traits), Problem> {
    let mut traits = Traits::default();
    let mut nodes = Vec::with_capacity(stream.documents.len());
    for document in &stream.documents {
        let mut node = resolve(&document.root, &mut traits, control)?;
        if !traits.duplicates.is_empty() {
            keep_last_values(&mut node);
        }
        nodes.push(node);
    }
    Ok((nodes, traits))
}
