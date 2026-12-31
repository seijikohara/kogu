//! Runs an expression on the nodes of an XML text.

use std::{cell::Cell, collections::HashSet, iter};

use kogu_tool::{Control, Problem, format as texts};

use super::{
    super::problem,
    functions,
    parse::{Axis, Expression, Operator, Start, Step, Test},
    value::{NodeId, Value, from_number, to_number},
};
use crate::xml::{Attribute, Tree, XmlKind, decode_attribute, normalize_lines};

/// The highest number of nodes that a query can look at. A step looks at a node again for each
/// context, so a short query can otherwise need the square of the number of nodes. A text
/// with 1 MB has up to 250,000 nodes, and a usual query looks at each of them a few times.
const MAX_VISITS: usize = 20_000_000;
/// The highest number of steps at the end of a path that run for one node at a time. Each of
/// the steps needs a part of the stack.
const MAX_LAZY_STEPS: usize = 10;
/// The number of nodes between two checks for a cancellation.
const CHECK_INTERVAL: usize = 1_000;

/// The node, its position, and the number of nodes in the current step.
#[derive(Clone, Copy, Debug)]
pub struct Context {
    /// The current node.
    pub node: NodeId,
    /// The position from 1.
    pub position: usize,
    /// The number of nodes.
    pub size: usize,
}

/// Receives a node of a result, and returns whether the search can stop.
type Receiver<'a> = dyn FnMut(NodeId) -> Result<bool, Problem> + 'a;

/// Runs expressions on a tree.
#[derive(Debug)]
pub struct Evaluator<'a> {
    tree: &'a Tree<'a>,
    control: &'a Control,
    /// The number of nodes that the query looked at.
    visits: Cell<usize>,
}

impl<'a> Evaluator<'a> {
    /// Creates an evaluator for a tree.
    pub const fn new(tree: &'a Tree<'a>, control: &'a Control) -> Self {
        Self {
            tree,
            control,
            visits: Cell::new(0),
        }
    }

    /// Counts the nodes that the query looks at.
    ///
    /// # Errors
    ///
    /// Returns a problem after the highest number of nodes, or if the user canceled the tool.
    fn look_at(&self, nodes: usize) -> Result<(), Problem> {
        let before = self.visits.get();
        self.add_visits(nodes);
        let visits = self.visits.get();
        if visits / CHECK_INTERVAL > before / CHECK_INTERVAL {
            self.control.check()?;
        }
        if visits > MAX_VISITS {
            let limit = texts::number(MAX_VISITS as u64);
            return Err(problem(format!(
                "The query looks at too many nodes. The limit is {limit}."
            ))
            .hint(
                "Start with a longer path, or add a condition to an earlier step, such as \
                 /shop/item[@id = '1'].",
            ));
        }
        Ok(())
    }

    fn add_visits(&self, nodes: usize) {
        self.visits.set(self.visits.get().saturating_add(nodes));
    }

    /// Returns the value of an expression.
    ///
    /// # Errors
    ///
    /// Returns a problem if an operand has a wrong type, or if the user canceled the tool.
    pub fn evaluate(&self, expression: &Expression, context: Context) -> Result<Value, Problem> {
        Ok(match expression {
            Expression::Text(text) => Value::Text(text.clone()),
            Expression::Number(number) => Value::Number(*number),
            Expression::Negative(value) => {
                Value::Number(-self.number(&self.evaluate(value, context)?))
            }
            Expression::Call(function, arguments) => {
                functions::call(self, *function, arguments, context)?
            }
            Expression::Binary(operator, left, right) => {
                self.binary(*operator, left, right, context)?
            }
            Expression::Filter(value, predicates) => {
                let mut nodes = self.nodes(value, context)?;
                for predicate in predicates {
                    nodes = self.filter(nodes, predicate)?;
                }
                Value::Nodes(nodes)
            }
            Expression::Path(start, steps) => {
                Value::Nodes(self.steps(self.start(start, context)?, steps)?)
            }
        })
    }

    /// Returns the truth value of an expression. The first node of a path is sufficient.
    ///
    /// # Errors
    ///
    /// Returns a problem if an operand has a wrong type, or if the user canceled the tool.
    pub fn is_true(&self, expression: &Expression, context: Context) -> Result<bool, Problem> {
        match expression {
            Expression::Path(start, steps) => {
                self.has_node(start, steps, context, &mut |_| Ok(true))
            }
            _ => Ok(self.evaluate(expression, context)?.is_true()),
        }
    }

    fn start(&self, start: &Start, context: Context) -> Result<Vec<NodeId>, Problem> {
        match start {
            Start::Document => Ok(vec![NodeId::new(0)]),
            Start::Current => Ok(vec![context.node]),
            Start::Nodes(value) => self.nodes(value, context),
        }
    }

    fn steps(&self, mut nodes: Vec<NodeId>, steps: &[Step]) -> Result<Vec<NodeId>, Problem> {
        for step in steps {
            nodes = self.step(&nodes, step)?;
        }
        Ok(nodes)
    }

    /// Returns whether a path has a node that the receiver accepts. The nodes have no order,
    /// and the search stops at the first accepted node.
    fn has_node(
        &self,
        start: &Start,
        steps: &[Step],
        context: Context,
        receiver: &mut Receiver,
    ) -> Result<bool, Problem> {
        // The last steps never find a node twice, so they can run for one node at a time. The
        // step before them compares its nodes, and it needs all contexts in their order.
        let last_steps = steps.iter().rev();
        let last_steps = last_steps
            .take(MAX_LAZY_STEPS)
            .take_while(|step| !step.axis.can_repeat());
        let first = steps.len().saturating_sub(last_steps.count() + 1);
        let nodes = self.steps(self.start(start, context)?, &steps[..first])?;
        self.search(&nodes, &steps[first..], receiver)
    }

    /// Runs the first step, and the other ones for each of its nodes.
    fn search(
        &self,
        nodes: &[NodeId],
        steps: &[Step],
        receiver: &mut Receiver,
    ) -> Result<bool, Problem> {
        let Some((step, steps)) = steps.split_first() else {
            for node in nodes {
                if receiver(*node)? {
                    return Ok(true);
                }
            }
            return Ok(false);
        };
        self.walk(nodes, step, &mut |node| {
            self.search(&[node], steps, &mut *receiver)
        })
    }

    fn nodes(&self, expression: &Expression, context: Context) -> Result<Vec<NodeId>, Problem> {
        match self.evaluate(expression, context)? {
            Value::Nodes(nodes) => Ok(nodes),
            _ => Err(
                problem("The query uses a value in a place where XPath needs nodes.")
                    .hint("Use a path on both sides of | and before [ or /."),
            ),
        }
    }

    fn binary(
        &self,
        operator: Operator,
        left: &Expression,
        right: &Expression,
        context: Context,
    ) -> Result<Value, Problem> {
        if operator == Operator::Union {
            let mut nodes = self.nodes(left, context)?;
            nodes.extend(self.nodes(right, context)?);
            nodes.sort_unstable();
            nodes.dedup();
            return Ok(Value::Nodes(nodes));
        }
        match operator {
            Operator::And => {
                let is_true = self.is_true(left, context)? && self.is_true(right, context)?;
                return Ok(Value::Boolean(is_true));
            }
            Operator::Or => {
                let is_true = self.is_true(left, context)? || self.is_true(right, context)?;
                return Ok(Value::Boolean(is_true));
            }
            Operator::Equal | Operator::NotEqual => {
                // The order of the operands has no effect. The search in the path with more
                // nodes can stop early.
                let (path, other) = match (left, right) {
                    (Expression::Path(..), _) if is_near(right) => (left, right),
                    _ => (right, left),
                };
                if let Expression::Path(start, steps) = path {
                    let other = self.evaluate(other, context)?;
                    let is_true = self.has_equal(operator, start, steps, &other, context)?;
                    return Ok(Value::Boolean(is_true));
                }
            }
            _ => {}
        }
        let left = self.evaluate(left, context)?;
        let right = self.evaluate(right, context)?;
        let calculate = |function: fn(f64, f64) -> f64| {
            Value::Number(function(self.number(&left), self.number(&right)))
        };
        Ok(match operator {
            Operator::Add => calculate(|a, b| a + b),
            Operator::Subtract => calculate(|a, b| a - b),
            Operator::Multiply => calculate(|a, b| a * b),
            Operator::Divide => calculate(|a, b| a / b),
            Operator::Remainder => calculate(|a, b| a % b),
            _ => Value::Boolean(self.compare(operator, &left, &right)?),
        })
    }

    /// Compares the nodes of a path with a value as in section 3.4 of the specification. The
    /// search stops at the first node that makes the comparison true.
    fn has_equal(
        &self,
        operator: Operator,
        start: &Start,
        steps: &[Step],
        other: &Value,
        context: Context,
    ) -> Result<bool, Problem> {
        let text = |node| {
            self.look_at(1)?;
            Ok(self.node_text(node))
        };
        match other {
            Value::Boolean(value) => {
                let has_node = self.has_node(start, steps, context, &mut |_| Ok(true))?;
                Ok(compare_booleans(operator, has_node, *value))
            }
            Value::Number(number) => self.has_node(start, steps, context, &mut |node| {
                Ok(compare_numbers(operator, to_number(&text(node)?), *number))
            }),
            Value::Text(_) | Value::Nodes(_) => {
                let others: HashSet<_> = self.texts(other)?.into_iter().collect();
                if others.is_empty() {
                    return Ok(false);
                }
                self.has_node(start, steps, context, &mut |node| {
                    Ok(compare_text(operator, &text(node)?, &others))
                })
            }
        }
    }

    /// Returns the text of each node, or the text of another value.
    fn texts(&self, value: &Value) -> Result<Vec<String>, Problem> {
        let Value::Nodes(nodes) = value else {
            return Ok(vec![self.text(value)]);
        };
        let mut texts = Vec::with_capacity(nodes.len());
        for node in nodes {
            self.look_at(1)?;
            texts.push(self.node_text(*node));
        }
        Ok(texts)
    }

    /// Compares two values as in section 3.4 of the specification.
    fn compare(&self, operator: Operator, left: &Value, right: &Value) -> Result<bool, Problem> {
        let is_equality = matches!(operator, Operator::Equal | Operator::NotEqual);
        let has_nodes = matches!(left, Value::Nodes(_)) || matches!(right, Value::Nodes(_));
        if !is_equality && !has_nodes {
            let (left, right) = (self.number(left), self.number(right));
            return Ok(compare_numbers(operator, left, right));
        }
        if let Value::Boolean(value) = left {
            return Ok(compare_booleans(operator, *value, right.is_true()));
        }
        if let Value::Boolean(value) = right {
            return Ok(compare_booleans(operator, left.is_true(), *value));
        }
        let is_number = matches!(left, Value::Number(_)) || matches!(right, Value::Number(_));
        if is_equality && !is_number {
            let left: HashSet<_> = self.texts(left)?.into_iter().collect();
            let right = self.texts(right)?;
            return Ok(right.iter().any(|text| compare_text(operator, text, &left)));
        }
        let numbers = |value: &Value| -> Result<Vec<f64>, Problem> {
            if let Value::Number(number) = value {
                return Ok(vec![*number]);
            }
            let texts = self.texts(value)?;
            Ok(texts.iter().map(|text| to_number(text)).collect())
        };
        let left = numbers(left)?;
        let right = numbers(right)?;
        for a in &left {
            self.look_at(right.len())?;
            if right.iter().any(|b| compare_numbers(operator, *a, *b)) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Returns the nodes of a step from all nodes. The nodes have the order of the source.
    fn step(&self, nodes: &[NodeId], step: &Step) -> Result<Vec<NodeId>, Problem> {
        let mut result = Vec::new();
        self.walk(nodes, step, &mut |node| {
            result.push(node);
            Ok(false)
        })?;
        if !result.is_sorted() {
            result.sort_unstable();
        }
        Ok(result)
    }

    /// Gives each node of a step to the receiver once. The contexts have the order of the
    /// source. Returns whether the receiver stopped the search.
    fn walk(
        &self,
        nodes: &[NodeId],
        step: &Step,
        receiver: &mut Receiver,
    ) -> Result<bool, Problem> {
        // Two contexts never have a common child or attribute.
        let can_repeat = nodes.len() > 1 && step.axis.can_repeat();
        // Without a position, the predicates give the same result for each context.
        let needs_position = step.predicates.iter().any(Expression::needs_position);
        // The other contexts have no node that is not before the last one too.
        let nodes = match nodes {
            [.., last] if step.axis == Axis::Preceding && !needs_position => {
                std::slice::from_ref(last)
            }
            _ => nodes,
        };
        // The nodes after a position in the first predicate have no effect.
        let last_position = match step.predicates.first() {
            Some(Expression::Number(position)) => Some(Value::Number(*position)),
            _ => None,
        };
        let mut seen = HashSet::new();
        for node in nodes {
            self.control.check()?;
            let mut found = Vec::new();
            for other in self.axis(*node, step.axis) {
                self.look_at(1)?;
                // An earlier context had the node, and all nodes after it in the direction.
                if can_repeat && !needs_position && !seen.insert(other) {
                    break;
                }
                if !self.is_match(other, step) {
                    continue;
                }
                if needs_position {
                    found.push(other);
                    if last_position == Some(Value::from(found.len())) {
                        break;
                    }
                } else if self.has_all(other, &step.predicates)? && receiver(other)? {
                    return Ok(true);
                }
            }
            for predicate in &step.predicates {
                found = self.filter(found, predicate)?;
            }
            for other in found {
                if (!can_repeat || seen.insert(other)) && receiver(other)? {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// Returns whether all predicates are true for a node. No predicate needs a position.
    fn has_all(&self, node: NodeId, predicates: &[Expression]) -> Result<bool, Problem> {
        let context = Context {
            node,
            position: 1,
            size: 1,
        };
        for predicate in predicates {
            self.look_at(1)?;
            if !self.is_true(predicate, context)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Keeps the nodes for which a predicate is true. A number is a position.
    fn filter(&self, nodes: Vec<NodeId>, predicate: &Expression) -> Result<Vec<NodeId>, Problem> {
        let size = nodes.len();
        let mut kept = Vec::new();
        for (index, node) in nodes.into_iter().enumerate() {
            self.look_at(1)?;
            let position = index + 1;
            let context = Context {
                node,
                position,
                size,
            };
            let is_kept = if predicate.is_number() {
                self.evaluate(predicate, context)? == Value::from(position)
            } else {
                self.is_true(predicate, context)?
            };
            if is_kept {
                kept.push(node);
            }
        }
        Ok(kept)
    }

    /// Returns the nodes in a direction. A direction to the start has the nearest node first.
    fn axis(&self, node: NodeId, axis: Axis) -> Box<dyn Iterator<Item = NodeId> + '_> {
        let NodeId { id, .. } = node;
        let nodes = &self.tree.nodes;
        let (parent, end) = if node.is_attribute() {
            (Some(id), id)
        } else {
            ((id > 0).then(|| nodes[id].parent), nodes[id].end)
        };
        let is_node = |id: &usize| self.is_node(*id);
        let range = |start: usize, end: usize| (start..end).filter(is_node).map(NodeId::new);
        let ancestors =
            || iter::successors(parent, |id| (*id > 0).then(|| nodes[*id].parent)).map(NodeId::new);
        match axis {
            Axis::Itself => Box::new(iter::once(node)),
            Axis::Parent => Box::new(parent.map(NodeId::new).into_iter()),
            Axis::Ancestor => Box::new(ancestors()),
            Axis::AncestorOrSelf => Box::new(iter::once(node).chain(ancestors())),
            Axis::Attribute => Box::new(self.attributes(node).into_iter()),
            Axis::Child | Axis::FollowingSibling | Axis::PrecedingSibling
                if node.is_attribute() =>
            {
                Box::new(iter::empty())
            }
            Axis::Child => Box::new(self.tree.children(id).filter(is_node).map(NodeId::new)),
            Axis::Descendant => Box::new(range((id + 1).min(end), end)),
            Axis::DescendantOrSelf => {
                Box::new(iter::once(node).chain(range((id + 1).min(end), end)))
            }
            // The content of the element follows its attributes.
            Axis::Following if node.is_attribute() => Box::new(range(id + 1, nodes.len())),
            Axis::Following => Box::new(range(end, nodes.len())),
            Axis::Preceding => {
                let before = (1..id).rev().filter(move |other| nodes[*other].end <= id);
                Box::new(before.filter(is_node).map(NodeId::new))
            }
            Axis::FollowingSibling => {
                let last = parent.map_or(0, |parent| nodes[parent].end);
                let after = move |id: usize| Some(nodes[id].end).filter(|next| *next < last);
                let siblings = iter::successors(after(id), move |id| after(*id));
                Box::new(siblings.filter(is_node).map(NodeId::new))
            }
            Axis::PrecedingSibling => {
                let siblings =
                    iter::successors(self.sibling_before(id), |id| self.sibling_before(*id));
                Box::new(siblings.filter(is_node).map(NodeId::new))
            }
        }
    }

    /// Returns the previous node with the same parent.
    fn sibling_before(&self, id: usize) -> Option<usize> {
        let nodes = &self.tree.nodes;
        let parent = nodes[id].parent;
        let mut before = id.checked_sub(1).filter(|before| *before != parent)?;
        while nodes[before].parent != parent {
            before = nodes[before].parent;
        }
        Some(before)
    }

    /// Returns the attributes. The declaration of a namespace is not an attribute of XPath.
    fn attributes(&self, node: NodeId) -> Vec<NodeId> {
        let element = self.tree.element(node.id).filter(|_| !node.is_attribute());
        let attributes = element.map_or(&[][..], |element| &element.attributes);
        attributes
            .iter()
            .enumerate()
            .filter(|(_, attribute)| {
                attribute.name != "xmlns" && !attribute.name.starts_with("xmlns:")
            })
            .map(|(index, _)| NodeId {
                id: node.id,
                attribute: index + 1,
            })
            .collect()
    }

    /// Returns whether a part of the tree is a node of XPath. The XML declaration, the
    /// document type, and the later parts of a text are not.
    fn is_node(&self, id: usize) -> bool {
        match &self.tree.nodes[id].kind {
            XmlKind::Doctype => false,
            XmlKind::Instruction(target, _) => *target != "xml",
            XmlKind::Text(_) | XmlKind::CData(_) => id == 0 || !self.is_text_after(id - 1, id),
            _ => true,
        }
    }

    /// Returns whether two parts in sequence are one text of XPath.
    fn is_text_after(&self, first: usize, second: usize) -> bool {
        let is_text = |id: usize| {
            let node = self.tree.nodes.get(id);
            node.is_some_and(|node| matches!(node.kind, XmlKind::Text(_) | XmlKind::CData(_)))
        };
        is_text(first)
            && is_text(second)
            && self.tree.nodes[first].parent == self.tree.nodes[second].parent
    }

    fn is_match(&self, node: NodeId, step: &Step) -> bool {
        let is_named = || {
            // The other types of nodes have no name for a test.
            node.is_attribute() || self.tree.element(node.id).is_some()
        };
        let is_principal = || is_named() && node.is_attribute() == (step.axis == Axis::Attribute);
        let kind = (!node.is_attribute()).then(|| &self.tree.nodes[node.id].kind);
        match &step.test {
            Test::Node => true,
            Test::AnyName => is_principal(),
            Test::Name(name) => is_principal() && self.name(node) == Some(name),
            Test::Prefix(prefix) => {
                let start = self.name(node).and_then(|name| name.split_once(':'));
                is_principal() && start.is_some_and(|(start, _)| start == prefix)
            }
            Test::Text => matches!(kind, Some(XmlKind::Text(_) | XmlKind::CData(_))),
            Test::Comment => matches!(kind, Some(XmlKind::Comment(_))),
            Test::Instruction(None) => matches!(kind, Some(XmlKind::Instruction(..))),
            Test::Instruction(Some(name)) => {
                matches!(kind, Some(XmlKind::Instruction(target, _)) if target == name)
            }
        }
    }

    /// Returns an attribute.
    pub fn attribute(&self, node: NodeId) -> Option<&Attribute<'a>> {
        let index = node.attribute.checked_sub(1)?;
        self.tree.element(node.id)?.attributes.get(index)
    }

    /// Returns the name of an element, an attribute, or a processing instruction.
    pub fn name(&self, node: NodeId) -> Option<&'a str> {
        if node.is_attribute() {
            return self.attribute(node).map(|attribute| attribute.name);
        }
        match &self.tree.nodes[node.id].kind {
            XmlKind::Element(element) => Some(element.name),
            XmlKind::Instruction(target, _) => Some(target),
            _ => None,
        }
    }

    /// Returns the value of an attribute of the nearest element that has it.
    pub fn inherited(&self, node: NodeId, name: &str) -> Option<String> {
        let mut id = node.id;
        loop {
            let attributes = self.tree.element(id).map(|element| &element.attributes);
            let found = attributes
                .into_iter()
                .flatten()
                .find(|attribute| attribute.name == name);
            if let Some(attribute) = found {
                return Some(decode_attribute(attribute.value).into_owned());
            }
            if id == 0 {
                return None;
            }
            id = self.tree.nodes[id].parent;
        }
    }

    /// Returns the text of a value.
    pub fn text(&self, value: &Value) -> String {
        match value {
            Value::Nodes(nodes) => nodes
                .first()
                .map_or_else(String::new, |node| self.node_text(*node)),
            Value::Text(text) => text.clone(),
            Value::Number(number) => from_number(*number),
            Value::Boolean(value) => value.to_string(),
        }
    }

    /// Returns the number of a value.
    pub fn number(&self, value: &Value) -> f64 {
        match value {
            Value::Number(number) => *number,
            Value::Boolean(value) => f64::from(u8::from(*value)),
            _ => to_number(&self.text(value)),
        }
    }

    /// Returns the text of a node without tags and entities.
    pub fn node_text(&self, node: NodeId) -> String {
        if let Some(attribute) = self.attribute(node) {
            return decode_attribute(attribute.value).into_owned();
        }
        self.add_visits(self.tree.nodes[node.id].end - node.id);
        match &self.tree.nodes[node.id].kind {
            XmlKind::Comment(text) | XmlKind::Instruction(_, text) => {
                normalize_lines(text).into_owned()
            }
            XmlKind::Text(_) | XmlKind::CData(_) => self
                .text_parts(node.id)
                .map(|id| self.tree.text(id))
                .collect(),
            _ => self.tree.text(node.id),
        }
    }

    /// Returns all parts of a text. The source can have a part in a CDATA section.
    pub fn text_parts(&self, first: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(Some(first), |id| {
            self.is_text_after(*id, id + 1).then(|| id + 1)
        })
    }
}

/// Returns whether an operand of a comparison has only nodes close to the current one. The
/// other values also need no search.
fn is_near(expression: &Expression) -> bool {
    let Expression::Path(start, steps) = expression else {
        return true;
    };
    let is_near = |step: &Step| step.axis == Axis::Parent || !step.axis.can_repeat();
    matches!(start, Start::Current) && steps.iter().all(is_near)
}

/// Returns whether a text and one of the others make an equality or an inequality true.
fn compare_text(operator: Operator, text: &str, others: &HashSet<String>) -> bool {
    let is_equal = others.contains(text);
    match operator {
        Operator::Equal => is_equal,
        // A pair with two different texts exists except if all texts are equal.
        _ => others.len() > usize::from(is_equal),
    }
}

fn compare_booleans(operator: Operator, left: bool, right: bool) -> bool {
    let number = |value: bool| f64::from(u8::from(value));
    compare_numbers(operator, number(left), number(right))
}

#[expect(
    clippy::float_cmp,
    reason = "XPath compares two numbers without a tolerance"
)]
fn compare_numbers(operator: Operator, left: f64, right: f64) -> bool {
    match operator {
        Operator::Equal => left == right,
        Operator::NotEqual => left != right,
        Operator::Less => left < right,
        Operator::LessOrEqual => left <= right,
        Operator::Greater => left > right,
        Operator::GreaterOrEqual => left >= right,
        _ => false,
    }
}
