//! Invented values that show the modes.

use kogu_tool::Input;

use crate::{
    query::QUERY,
    tool::{
        COMPARE_MODE, CONVERT_MODE, FORMAT_MODE, OTHER, QUERY_MODE, SCHEMA_MODE, SOURCE, TYPES_MODE,
    },
};

/// An order in one line. The numbers have more digits than a program usually keeps.
const ORDER: &str = r#"{"order":12345678901234567890,"placed":"2026-12-31T09:30:00Z","customer":{"name":"Aiko Mori","email":"aiko@example.com"},"items":[{"sku":"TEA-01","name":"Green tea","price":4.50,"count":2},{"sku":"CUP-07","name":"Cup","price":12.00,"count":1,"gift":true}],"note":null}"#;

/// The settings of an invented service. YAML has no other sign for the date.
const SERVICE: &str = "# The settings of the shop
name = \"shop\"
released = 2026-12-31

[server]
host = \"shop.example.com\"
ports = [8080, 8443]

[[routes]]
path = \"/orders\"
timeout = 1.50

[[routes]]
path = \"/items\"
public = true
";

/// The settings of the same service after a change, in another format.
const OTHER_SERVICE: &str = "name: shop
released: 2026-12-31
server:
  ports: [8080, 9443]
  host: shop.example.com
routes:
  - path: /orders
    timeout: 1.5
    public: true
  - path: /items
";

/// Returns the example of a mode.
pub fn example(mode: &'static str) -> Option<Input> {
    let input = Input::new(mode);
    match mode {
        FORMAT_MODE => Some(input.with(SOURCE, ORDER)),
        QUERY_MODE => Some(
            input
                .with(SOURCE, ORDER)
                .with(QUERY, "$.items[?@.price > 4].name"),
        ),
        COMPARE_MODE => Some(input.with(SOURCE, SERVICE).with(OTHER, OTHER_SERVICE)),
        CONVERT_MODE => Some(input.with(SOURCE, SERVICE).with_choice("to", "yaml")),
        SCHEMA_MODE | TYPES_MODE => Some(input.with(SOURCE, ORDER)),
        _ => None,
    }
}
