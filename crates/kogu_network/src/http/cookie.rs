//! The cookies in an answer.

use hyper::{HeaderMap, header::SET_COOKIE};
use kogu_tool::{Cell, Column, Table};

/// Returns a table with one row per header `Set-Cookie`, or `None` without a cookie.
pub fn table(headers: &HeaderMap) -> Option<Table> {
    let rows: Vec<_> = headers
        .get_all(SET_COOKIE)
        .iter()
        .map(|value| row(&String::from_utf8_lossy(value.as_bytes())))
        .collect();
    let columns = ["Name", "Value", "Domain", "Path", "Expires", "Attributes"];
    (!rows.is_empty()).then(|| Table {
        title: "Cookies".to_owned(),
        columns: columns.map(Column::new).into(),
        rows,
    })
}

fn row(header: &str) -> Vec<Cell> {
    let mut parts = header.split(';').map(str::trim);
    let pair = parts.next().unwrap_or_default();
    // RFC 6265 treats a pair without a `=` as an error, but browsers read a value.
    let (name, value) = pair.split_once('=').unwrap_or(("", pair));
    let mut domain = "";
    let mut place = "";
    let mut expires = String::new();
    let mut others = Vec::new();
    for part in parts.filter(|part| !part.is_empty()) {
        let (key, value) = part.split_once('=').unwrap_or((part, ""));
        match key.trim().to_ascii_lowercase().as_str() {
            "domain" => domain = value,
            "path" => place = value,
            // `Max-Age` has priority over `Expires`.
            "max-age" => expires = format!("after {value} s"),
            "expires" if expires.is_empty() => value.clone_into(&mut expires),
            "expires" => {}
            _ => others.push(part),
        }
    }
    let others = others.join(", ");
    [name.trim(), value.trim(), domain, place, &expires, &others]
        .map(Cell::from)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(header: &str) -> Vec<String> {
        row(header).into_iter().map(|cell| cell.text).collect()
    }

    #[test]
    fn a_cookie_has_its_attributes() {
        // The header is the example of RFC 6265, section 3.1, with more attributes.
        assert_eq!(
            texts("lang=en-US; Path=/; Domain=example.com; Secure; HttpOnly; SameSite=Lax"),
            [
                "lang",
                "en-US",
                "example.com",
                "/",
                "",
                "Secure, HttpOnly, SameSite=Lax"
            ]
        );
        assert_eq!(
            texts("a=b=c; Max-Age=60; Expires=Wed, 09 Jun 2021 10:18:14 GMT")[..5],
            ["a", "b=c", "", "", "after 60 s"]
        );
        assert_eq!(texts("a")[..2], ["", "a"]);
        assert_eq!(texts("")[..2], ["", ""]);
        assert_eq!(table(&HeaderMap::new()), None);
    }
}
