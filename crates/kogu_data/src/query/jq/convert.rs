//! Converts values between the common model and the library.

use jaq_core::ValT;
use jaq_json::{Num, Val};
use kogu_tool::Problem;

use super::super::problem;
use crate::value::{Kind, MAX_DEPTH, Member, Node};

/// The highest whole number that a floating-point number contains exactly.
const MAX_EXACT: f64 = 9_007_199_254_740_992.0;

/// Converts a value for a filter. A number keeps its digits as long as the filter does not
/// calculate with it.
pub fn to_value(node: &Node) -> Val {
    match &node.kind {
        Kind::Null => Val::Null,
        Kind::Bool(value) => Val::Bool(*value),
        Kind::Number(number) => Val::from_num(number).unwrap_or_default(),
        Kind::NotFinite(number) => Val::from(number.name().to_owned()),
        Kind::Text(text) | Kind::Date(text) => Val::from(text.clone()),
        Kind::List(items) => items.iter().map(to_value).collect(),
        Kind::Map(members) => {
            let members = members
                .iter()
                .map(|member| (Val::from(member.key.clone()), to_value(&member.value)));
            Val::obj(members.collect())
        }
    }
}

/// Converts the result of a filter.
///
/// # Errors
///
/// Returns a problem if the value has too many levels.
pub fn to_node(value: &Val, level: usize) -> Result<Node, Problem> {
    if level > MAX_DEPTH {
        let message = format!("The result has more than {MAX_DEPTH} levels.");
        return Err(problem(message).hint("Return a smaller part of the value."));
    }
    let kind = match value {
        Val::Null => Kind::Null,
        Val::Bool(value) => Kind::Bool(*value),
        Val::Num(number) => to_number(number),
        Val::TStr(bytes) | Val::BStr(bytes) => Kind::text(String::from_utf8_lossy(bytes)),
        Val::Arr(items) => {
            let items: Result<_, _> = items.iter().map(|item| to_node(item, level + 1)).collect();
            Kind::List(items?)
        }
        Val::Obj(members) => {
            let mut result = Vec::with_capacity(members.len());
            for (key, value) in members.iter() {
                let key = match key {
                    Val::TStr(bytes) | Val::BStr(bytes) => {
                        String::from_utf8_lossy(bytes).into_owned()
                    }
                    key => key.to_string(),
                };
                result.push(Member {
                    key,
                    key_span: 0..0,
                    value: to_node(value, level + 1)?,
                });
            }
            Kind::Map(result)
        }
    };
    Ok(kind.into())
}

/// Returns a number in the syntax of JSON. The program jq writes `null` for NaN, the highest
/// number for the infinity, and no point for a whole number.
fn to_number(number: &Num) -> Kind {
    match number {
        Num::Dec(digits) => Kind::Number(digits.to_string()),
        Num::Float(number) if number.is_nan() => Kind::Null,
        Num::Float(number) => {
            let number = number.clamp(f64::MIN, f64::MAX);
            Kind::Number(if number.fract() == 0.0 && number.abs() < MAX_EXACT {
                format!("{number:.0}")
            } else {
                format!("{number:?}")
            })
        }
        number => Kind::Number(number.to_string()),
    }
}
