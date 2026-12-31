//! Reads an XPath 1.0 into a tree, <https://www.w3.org/TR/xpath-10/>.

use std::ops::Range;

use kogu_tool::Problem;

use super::{
    super::problem,
    functions::Function,
    lex::{Token, TokenKind, split},
};

/// The highest number of brackets inside each other. The parser calls itself for each level.
const MAX_NESTING: usize = 100;

/// An expression.
#[derive(Debug)]
pub enum Expression {
    /// Two operands with an operator between them.
    Binary(Operator, Box<Self>, Box<Self>),
    /// A number with the other sign.
    Negative(Box<Self>),
    /// A text.
    Text(String),
    /// A number.
    Number(f64),
    /// A function with its arguments.
    Call(Function, Vec<Self>),
    /// An expression with predicates.
    Filter(Box<Self>, Vec<Self>),
    /// Steps from a start.
    Path(Start, Vec<Step>),
}

/// The start of a path.
#[derive(Debug)]
pub enum Start {
    /// The document.
    Document,
    /// The current node.
    Current,
    /// The nodes of an expression.
    Nodes(Box<Expression>),
}

/// An operator with two operands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operator {
    /// `or`
    Or,
    /// `and`
    And,
    /// `=`
    Equal,
    /// `!=`
    NotEqual,
    /// `<`
    Less,
    /// `<=`
    LessOrEqual,
    /// `>`
    Greater,
    /// `>=`
    GreaterOrEqual,
    /// `+`
    Add,
    /// `-`
    Subtract,
    /// `*`
    Multiply,
    /// `div`
    Divide,
    /// `mod`
    Remainder,
    /// `|`
    Union,
}

/// The operators of each level from the weakest to the strongest. The sign for the negative
/// number is between the last two levels.
const LEVELS: &[&[(&str, Operator)]] = &[
    &[("or", Operator::Or)],
    &[("and", Operator::And)],
    &[("=", Operator::Equal), ("!=", Operator::NotEqual)],
    &[
        ("<", Operator::Less),
        ("<=", Operator::LessOrEqual),
        (">", Operator::Greater),
        (">=", Operator::GreaterOrEqual),
    ],
    &[("+", Operator::Add), ("-", Operator::Subtract)],
    &[
        ("*", Operator::Multiply),
        ("div", Operator::Divide),
        ("mod", Operator::Remainder),
    ],
];

/// A step of a path.
#[derive(Debug)]
pub struct Step {
    /// The direction.
    pub axis: Axis,
    /// The nodes that stay.
    pub test: Test,
    /// The conditions.
    pub predicates: Vec<Expression>,
}

impl Expression {
    /// Returns whether the value is a number. As a predicate, a number is a position.
    pub const fn is_number(&self) -> bool {
        match self {
            Self::Number(_) | Self::Negative(_) => true,
            Self::Binary(operator, ..) => matches!(
                operator,
                Operator::Add
                    | Operator::Subtract
                    | Operator::Multiply
                    | Operator::Divide
                    | Operator::Remainder
            ),
            Self::Call(function, _) => function.is_number(),
            Self::Text(_) | Self::Filter(..) | Self::Path(..) => false,
        }
    }

    /// Returns whether the result of a predicate depends on the position of the node, or on
    /// the number of nodes.
    pub fn needs_position(&self) -> bool {
        self.is_number() || self.has_position()
    }

    /// Returns whether an expression calls `position` or `last` for its own node. A predicate
    /// inside the expression has other nodes.
    fn has_position(&self) -> bool {
        match self {
            Self::Text(_) | Self::Number(_) => false,
            Self::Negative(value) | Self::Filter(value, _) => value.has_position(),
            Self::Path(Start::Nodes(value), _) => value.has_position(),
            Self::Path(..) => false,
            Self::Binary(_, left, right) => left.has_position() || right.has_position(),
            Self::Call(Function::Position | Function::Last, _) => true,
            Self::Call(_, arguments) => arguments.iter().any(Self::has_position),
        }
    }
}

/// The direction of a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// The nodes around the node, from the nearest one.
    Ancestor,
    /// The node and the nodes around it.
    AncestorOrSelf,
    /// The attributes.
    Attribute,
    /// The nodes directly inside the node.
    Child,
    /// All nodes inside the node.
    Descendant,
    /// The node and all nodes inside it.
    DescendantOrSelf,
    /// All nodes after the end of the node.
    Following,
    /// The later nodes with the same parent.
    FollowingSibling,
    /// The node around the node.
    Parent,
    /// All nodes that end before the node.
    Preceding,
    /// The earlier nodes with the same parent.
    PrecedingSibling,
    /// The node.
    Itself,
}

impl Axis {
    /// Returns whether two different nodes can have a common node in the direction.
    pub const fn can_repeat(self) -> bool {
        !matches!(self, Self::Itself | Self::Child | Self::Attribute)
    }
}

const AXES: &[(&str, Axis)] = &[
    ("ancestor", Axis::Ancestor),
    ("ancestor-or-self", Axis::AncestorOrSelf),
    ("attribute", Axis::Attribute),
    ("child", Axis::Child),
    ("descendant", Axis::Descendant),
    ("descendant-or-self", Axis::DescendantOrSelf),
    ("following", Axis::Following),
    ("following-sibling", Axis::FollowingSibling),
    ("parent", Axis::Parent),
    ("preceding", Axis::Preceding),
    ("preceding-sibling", Axis::PrecedingSibling),
    ("self", Axis::Itself),
];

/// The condition for the type and the name of a node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Test {
    /// Each element, or each attribute on the axis of the attributes.
    AnyName,
    /// A name as the content writes it, with its prefix.
    Name(String),
    /// Each name with a prefix.
    Prefix(String),
    /// Each node.
    Node,
    /// A text.
    Text,
    /// A comment.
    Comment,
    /// A processing instruction, with an optional target.
    Instruction(Option<String>),
}

/// Reads a query.
///
/// # Errors
///
/// Returns a problem with the place of the first error.
pub fn parse(query: &str) -> Result<Expression, Problem> {
    let mut parser = Parser {
        tokens: split(query)?,
        next: 0,
        level: 0,
        length: query.len(),
    };
    let expression = parser.expression()?;
    match parser.tokens.get(parser.next) {
        None => Ok(expression),
        Some(_) => Err(parser.wrong("an operator or the end of the query")),
    }
}

struct Parser<'a> {
    tokens: Vec<Token<'a>>,
    next: usize,
    level: usize,
    length: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<TokenKind<'a>> {
        self.tokens.get(self.next).map(|token| token.kind)
    }

    fn accept(&mut self, kind: TokenKind) -> bool {
        let is_equal = self.peek() == Some(kind);
        self.next += usize::from(is_equal);
        is_equal
    }

    fn sign(&mut self, sign: &'static str) -> bool {
        self.accept(TokenKind::Sign(sign))
    }

    fn operator(&mut self, sign: &'static str) -> bool {
        self.accept(TokenKind::Operator(sign))
    }

    fn close(&mut self, sign: &'static str) -> Result<(), Problem> {
        if self.sign(sign) {
            Ok(())
        } else {
            Err(self.wrong(sign))
        }
    }

    /// Creates a problem at the next token. The end of the query has no sign for the mark.
    fn wrong(&self, expected: &str) -> Problem {
        let Some(token) = self.tokens.get(self.next) else {
            return problem(format!("The query ends before {expected}."))
                .hint("Complete the query.")
                .at(self.length..self.length);
        };
        problem(format!("The query needs {expected} here."))
            .hint("Check the query at the mark.")
            .at(token.place.clone())
    }

    fn place(&self, index: usize) -> Range<usize> {
        self.tokens
            .get(index)
            .map_or(self.length..self.length, |token| token.place.clone())
    }

    /// Reads a part inside brackets.
    fn nested<T>(
        &mut self,
        read: impl FnOnce(&mut Self) -> Result<T, Problem>,
    ) -> Result<T, Problem> {
        if self.level == MAX_NESTING {
            return Err(problem(format!(
                "The query has more than {MAX_NESTING} brackets inside each other."
            ))
            .hint("Remove the brackets that the query does not need.")
            .at(self.place(self.next)));
        }
        self.level += 1;
        let result = read(self);
        self.level -= 1;
        result
    }

    fn expression(&mut self) -> Result<Expression, Problem> {
        self.nested(|parser| parser.binary(0))
    }

    fn binary(&mut self, level: usize) -> Result<Expression, Problem> {
        let Some(operators) = LEVELS.get(level) else {
            return self.unary();
        };
        let mut left = self.binary(level + 1)?;
        while let Some((_, operator)) = operators.iter().find(|(sign, _)| self.operator(sign)) {
            let right = self.binary(level + 1)?;
            left = Expression::Binary(*operator, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Expression, Problem> {
        let mut signs = 0_usize;
        while self.operator("-") {
            signs += 1;
        }
        let mut left = self.path()?;
        while self.operator("|") {
            let right = self.path()?;
            left = Expression::Binary(Operator::Union, Box::new(left), Box::new(right));
        }
        // Two signs also change a text into a number.
        for _ in 0..signs.min(2 - signs % 2) {
            left = Expression::Negative(Box::new(left));
        }
        Ok(left)
    }

    fn path(&mut self) -> Result<Expression, Problem> {
        let mut steps = Vec::new();
        let start = if self.operator("//") {
            steps.push(all_inside());
            Start::Document
        } else if self.operator("/") {
            if !self.starts_step() {
                return Ok(Expression::Path(Start::Document, steps));
            }
            Start::Document
        } else if self.starts_step() {
            Start::Current
        } else {
            let mut value = self.primary()?;
            let predicates = self.predicates()?;
            if !predicates.is_empty() {
                value = Expression::Filter(Box::new(value), predicates);
            }
            if self.operator("//") {
                steps.push(all_inside());
            } else if !self.operator("/") {
                return Ok(value);
            }
            Start::Nodes(Box::new(value))
        };
        loop {
            steps.push(self.step()?);
            if self.operator("//") {
                steps.push(all_inside());
            } else if !self.operator("/") {
                return Ok(Expression::Path(start, steps));
            }
        }
    }

    /// Returns whether the next token starts a step, and not a function or a value.
    fn starts_step(&self) -> bool {
        match self.peek() {
            Some(TokenKind::Star | TokenKind::Sign("@" | "." | "..")) => true,
            Some(TokenKind::Name(name)) => {
                let has_bracket = self
                    .tokens
                    .get(self.next + 1)
                    .is_some_and(|token| token.kind == TokenKind::Sign("("));
                !has_bracket || node_type(name).is_some()
            }
            _ => false,
        }
    }

    fn step(&mut self) -> Result<Step, Problem> {
        let short = |axis| Step {
            axis,
            test: Test::Node,
            predicates: Vec::new(),
        };
        if self.sign(".") {
            return Ok(short(Axis::Itself));
        }
        if self.sign("..") {
            return Ok(short(Axis::Parent));
        }
        let axis = self.axis()?;
        let test = self.test()?;
        let predicates = self.predicates()?;
        Ok(Step {
            axis,
            test,
            predicates,
        })
    }

    fn axis(&mut self) -> Result<Axis, Problem> {
        if self.sign("@") {
            return Ok(Axis::Attribute);
        }
        let is_axis =
            self.tokens.get(self.next + 1).map(|token| token.kind) == Some(TokenKind::Sign("::"));
        let (Some(TokenKind::Name(name)), true) = (self.peek(), is_axis) else {
            return Ok(Axis::Child);
        };
        let Some((_, axis)) = AXES.iter().find(|(known, _)| *known == name) else {
            return Err(problem(format!("Kogu has no axis {name}."))
                .hint("Use an axis such as child, descendant, parent, or following-sibling.")
                .at(self.place(self.next)));
        };
        self.next += 2;
        Ok(*axis)
    }

    fn test(&mut self) -> Result<Test, Problem> {
        if self.accept(TokenKind::Star) {
            return Ok(Test::AnyName);
        }
        let Some(TokenKind::Name(name)) = self.peek() else {
            return Err(self.wrong("a name"));
        };
        self.next += 1;
        if let Some(prefix) = name.strip_suffix(":*") {
            return Ok(Test::Prefix(prefix.to_owned()));
        }
        if !self.sign("(") {
            return Ok(Test::Name(name.to_owned()));
        }
        let Some(mut test) = node_type(name) else {
            self.next -= 1;
            return Err(self.wrong("a name without a bracket"));
        };
        if let (Test::Instruction(target), Some(TokenKind::Literal(text))) =
            (&mut test, self.peek())
        {
            *target = Some(text.to_owned());
            self.next += 1;
        }
        self.close(")")?;
        Ok(test)
    }

    fn predicates(&mut self) -> Result<Vec<Expression>, Problem> {
        let mut predicates = Vec::new();
        while self.sign("[") {
            predicates.push(self.expression()?);
            self.close("]")?;
        }
        Ok(predicates)
    }

    fn primary(&mut self) -> Result<Expression, Problem> {
        let start = self.next;
        self.next += 1;
        match self.tokens.get(start).map(|token| token.kind) {
            Some(TokenKind::Literal(text)) => Ok(Expression::Text(text.to_owned())),
            Some(TokenKind::Number(number)) => Ok(Expression::Number(number)),
            Some(TokenKind::Sign("(")) => {
                let value = self.expression()?;
                self.close(")")?;
                Ok(value)
            }
            Some(TokenKind::Sign("$")) => Err(problem("The query has no value for a variable.")
                .hint("Write the value in the place of the variable.")
                .at(self.place(start).start..self.place(start + 1).end)),
            Some(TokenKind::Name(name)) => self.call(name, start),
            _ => {
                self.next = start;
                Err(self.wrong("a path or a value"))
            }
        }
    }

    fn call(&mut self, name: &str, start: usize) -> Result<Expression, Problem> {
        let place = self.place(start);
        let function = Function::from_name(name).ok_or_else(|| {
            problem(format!("Kogu has no XPath function {name}."))
                .hint("Use a function of XPath 1.0, such as contains, count, or normalize-space.")
                .at(place.clone())
        })?;
        self.close("(")?;
        let mut arguments = Vec::new();
        if !self.sign(")") {
            loop {
                arguments.push(self.expression()?);
                if !self.sign(",") {
                    break;
                }
            }
            self.close(")")?;
        }
        if !function.arguments().contains(&arguments.len()) {
            return Err(problem(format!(
                "The function {name} has a wrong number of arguments."
            ))
            .hint(function.hint())
            .at(place));
        }
        Ok(Expression::Call(function, arguments))
    }
}

/// Returns the step for `//`.
const fn all_inside() -> Step {
    Step {
        axis: Axis::DescendantOrSelf,
        test: Test::Node,
        predicates: Vec::new(),
    }
}

fn node_type(name: &str) -> Option<Test> {
    Some(match name {
        "node" => Test::Node,
        "text" => Test::Text,
        "comment" => Test::Comment,
        "processing-instruction" => Test::Instruction(None),
        _ => return None,
    })
}
