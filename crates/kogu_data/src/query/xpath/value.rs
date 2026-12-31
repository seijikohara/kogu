//! The values of XPath.

/// A node. The order is the order of the source. The attributes of an element come after the
/// element and before its content.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId {
    /// The position in the tree.
    pub id: usize,
    /// The number of the attribute from 1, or 0 for the node itself.
    pub attribute: usize,
}

impl NodeId {
    /// Creates the identifier of a node that is not an attribute.
    pub const fn new(id: usize) -> Self {
        Self { id, attribute: 0 }
    }

    /// Returns whether the node is an attribute.
    pub const fn is_attribute(self) -> bool {
        self.attribute > 0
    }
}

/// The result of an expression.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// Nodes in the order of the source without duplicates.
    Nodes(Vec<NodeId>),
    /// A text.
    Text(String),
    /// A number.
    Number(f64),
    /// A truth value.
    Boolean(bool),
}

impl From<usize> for Value {
    #[expect(
        clippy::cast_precision_loss,
        reason = "a source has less than 2^53 nodes and characters"
    )]
    fn from(number: usize) -> Self {
        Self::Number(number as f64)
    }
}

impl Value {
    /// Returns the truth value of the function boolean.
    pub fn is_true(&self) -> bool {
        match self {
            Self::Nodes(nodes) => !nodes.is_empty(),
            Self::Text(text) => !text.is_empty(),
            Self::Number(number) => *number != 0.0 && !number.is_nan(),
            Self::Boolean(value) => *value,
        }
    }
}

/// Returns the number of a text. A text that is not a number of XPath gives NaN.
pub fn to_number(text: &str) -> f64 {
    let text = text.trim_matches([' ', '\t', '\r', '\n']);
    let digits = text.strip_prefix('-').unwrap_or(text);
    let is_number = digits.contains(|c: char| c.is_ascii_digit())
        && digits.chars().all(|c| c.is_ascii_digit() || c == '.')
        && digits.matches('.').count() <= 1;
    if is_number {
        text.parse().unwrap_or(f64::NAN)
    } else {
        f64::NAN
    }
}

/// Returns the text of a number. XPath has no exponent and no negative zero.
pub fn from_number(number: f64) -> String {
    if number == 0.0 {
        "0".to_owned()
    } else if number.is_nan() {
        "NaN".to_owned()
    } else if number.is_infinite() {
        let sign = if number < 0.0 { "-" } else { "" };
        format!("{sign}Infinity")
    } else {
        number.to_string()
    }
}
