//! Converts values to the type of the crate `serde_json`, which other libraries use.

use kogu_tool::{Control, Problem};
use serde_json::{Map, Number, Value};

use crate::value::{Kind, Node};

/// Converts a value for a library. A number loses the digits that a floating-point number
/// does not have.
///
/// # Errors
///
/// Returns a problem if the user canceled the tool.
pub fn to_value(node: &Node, control: &Control) -> Result<Value, Problem> {
    Ok(match &node.kind {
        Kind::Null => Value::Null,
        Kind::Bool(value) => Value::Bool(*value),
        Kind::Number(number) => to_number(number).map_or(Value::Null, Value::Number),
        Kind::NotFinite(number) => Value::from(number.name()),
        Kind::Text(text) | Kind::Date(text) => Value::from(text.as_str()),
        Kind::List(items) => {
            control.check()?;
            let items: Result<_, _> = items.iter().map(|item| to_value(item, control)).collect();
            Value::Array(items?)
        }
        Kind::Map(members) => {
            control.check()?;
            let mut map = Map::with_capacity(members.len());
            for member in members {
                map.insert(member.key.clone(), to_value(&member.value, control)?);
            }
            Value::Object(map)
        }
    })
}

/// Returns the nearest number of the library. A number that is too large becomes the largest
/// one.
fn to_number(number: &str) -> Option<Number> {
    number.parse().ok().or_else(|| {
        let number = number.parse::<f64>().ok()?;
        Number::from_f64(number.clamp(f64::MIN, f64::MAX))
    })
}
