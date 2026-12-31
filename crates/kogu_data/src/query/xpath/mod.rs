//! XPath 1.0, <https://www.w3.org/TR/xpath-10/>.
//!
//! A name in a query matches the name as the content writes it, with its prefix. A name
//! without a prefix also finds the elements of a default namespace, so a query needs no
//! list of namespaces. The axis `namespace` and the function `id` are not available.

mod evaluate;
mod functions;
mod lex;
mod parse;
mod value;

use std::collections::HashMap;

use kogu_tool::{Control, Problem};

use crate::xml::{Tree, XmlKind, inline};
use evaluate::{Context, Evaluator};
use value::{NodeId, Value};

/// The result of a query.
#[derive(Debug)]
pub enum Answer<'a> {
    /// The matching nodes.
    Nodes(Nodes<'a>),
    /// The text of a calculated value.
    Value(String),
}

/// Runs a query on a tree.
///
/// # Errors
///
/// Returns a problem with a place in the query if the query is wrong.
pub fn select<'a>(
    tree: &'a Tree<'a>,
    query: &str,
    control: &'a Control,
) -> Result<Answer<'a>, Problem> {
    let expression = parse::parse(query)?;
    let evaluator = Evaluator::new(tree, control);
    let context = Context {
        node: NodeId::new(0),
        position: 1,
        size: 1,
    };
    Ok(match evaluator.evaluate(&expression, context)? {
        Value::Nodes(nodes) => Answer::Nodes(Nodes {
            tree,
            evaluator,
            nodes,
            positions: positions(tree),
        }),
        value => Answer::Value(evaluator.text(&value)),
    })
}

/// Nodes in the order of the source.
#[derive(Debug)]
pub struct Nodes<'a> {
    tree: &'a Tree<'a>,
    evaluator: Evaluator<'a>,
    nodes: Vec<NodeId>,
    positions: Vec<Option<usize>>,
}

/// A node that matches a query.
#[derive(Debug, PartialEq, Eq)]
pub struct Found {
    /// The place as an XPath.
    pub location: String,
    /// The first byte in the source.
    pub start: usize,
    /// An element as XML, or the text of an attribute or a text.
    pub text: String,
    /// Whether the node is an element.
    pub is_element: bool,
}

impl Nodes<'_> {
    /// Returns the number of nodes.
    pub const fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Returns the description of each node.
    pub fn iter(&self) -> impl Iterator<Item = Found> + '_ {
        self.nodes.iter().map(|node| {
            let attribute = self.evaluator.attribute(*node);
            let kind = &self.tree.nodes[node.id].kind;
            let is_text = matches!(kind, XmlKind::Text(_) | XmlKind::CData(_));
            let text = if attribute.is_some() || is_text {
                self.evaluator.node_text(*node)
            } else {
                inline(self.tree, node.id)
            };
            let start = attribute.map_or(self.tree.nodes[node.id].span.start, |attribute| {
                attribute.span.start
            });
            Found {
                location: self.location(*node),
                start,
                text,
                is_element: attribute.is_none() && matches!(kind, XmlKind::Element(_)),
            }
        })
    }

    fn location(&self, node: NodeId) -> String {
        let mut steps = Vec::new();
        if let Some(attribute) = self.evaluator.attribute(node) {
            steps.push(format!("@{}", attribute.name));
        }
        let mut id = node.id;
        while id > 0 {
            let name = step_name(&self.tree.nodes[id].kind);
            steps.push(match self.positions.get(id) {
                Some(Some(position)) => format!("{name}[{position}]"),
                _ => name,
            });
            id = self.tree.nodes[id].parent;
        }
        steps.reverse();
        format!("/{}", steps.join("/"))
    }
}

fn step_name(kind: &XmlKind) -> String {
    match kind {
        XmlKind::Element(element) => element.name.to_owned(),
        XmlKind::Text(_) | XmlKind::CData(_) => "text()".to_owned(),
        XmlKind::Comment(_) => "comment()".to_owned(),
        XmlKind::Instruction(target, _) => format!("processing-instruction('{target}')"),
        XmlKind::Document | XmlKind::Doctype => String::new(),
    }
}

/// Returns the position of each node between the siblings with the same name. A node without
/// such a sibling has no position.
fn positions(tree: &Tree) -> Vec<Option<usize>> {
    let mut positions = vec![None; tree.nodes.len()];
    let mut seen: HashMap<(usize, String), (usize, usize)> = HashMap::new();
    let mut last_text = None;
    for (id, node) in tree.nodes.iter().enumerate().skip(1) {
        if matches!(node.kind, XmlKind::Text(_) | XmlKind::CData(_)) {
            // XPath sees a text and the CDATA section after it as one node.
            let is_continued = last_text == Some((node.parent, id - 1));
            last_text = Some((node.parent, id));
            if is_continued {
                continue;
            }
        }
        let (first, count) = seen
            .entry((node.parent, step_name(&node.kind)))
            .or_insert((id, 0));
        *count += 1;
        if *count > 1 {
            positions[*first] = Some(1);
            positions[id] = Some(*count);
        }
    }
    positions
}

#[cfg(test)]
mod tests;
