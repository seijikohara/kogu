//! Invented values that show the modes.

use kogu_tool::Input;

use crate::tool::{FORMAT_MODE, SOURCE};

/// An order in one line. The numbers have more digits than a program usually keeps.
const ORDER: &str = r#"{"order":12345678901234567890,"placed":"2026-12-31T09:30:00Z","customer":{"name":"Aiko Mori","email":"aiko@example.com"},"items":[{"sku":"TEA-01","name":"Green tea","price":4.50,"count":2},{"sku":"CUP-07","name":"Cup","price":12.00,"count":1,"gift":true}],"note":null}"#;

/// Returns the example of a mode.
pub fn example(mode: &'static str) -> Option<Input> {
    let input = Input::new(mode);
    match mode {
        FORMAT_MODE => Some(input.with(SOURCE, ORDER)),
        _ => None,
    }
}
