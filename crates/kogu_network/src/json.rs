//! The layout of JSON.

use serde::de::IgnoredAny;

const INDENT: &str = "  ";

/// Writes JSON with one value per line. The function changes only the spaces, so the
/// digits of a number and the order of the keys stay.
///
/// The result is `None` if the text is not JSON, or if the result is longer than `limit`.
pub fn pretty(text: &str, limit: usize) -> Option<String> {
    let text = text.trim_start_matches('\u{feff}').trim();
    serde_json::from_str::<IgnoredAny>(text).ok()?;
    let mut output = String::with_capacity(text.len().min(limit));
    let mut depth = 0_usize;
    let mut kept_from = 0;
    let mut is_string = false;
    let mut is_escape = false;
    let bytes = text.as_bytes();
    for (index, byte) in bytes.iter().enumerate() {
        if is_string {
            match byte {
                _ if is_escape => is_escape = false,
                b'\\' => is_escape = true,
                b'"' => is_string = false,
                _ => {}
            }
            continue;
        }
        if *byte == b'"' {
            is_string = true;
            continue;
        }
        if !matches!(
            byte,
            b'{' | b'[' | b'}' | b']' | b',' | b':' | b' ' | b'\t' | b'\n' | b'\r'
        ) {
            continue;
        }
        output.push_str(&text[kept_from..index]);
        kept_from = index + 1;
        match byte {
            b'{' | b'[' => {
                output.push(char::from(*byte));
                depth += 1;
                if !is_closed(&bytes[index + 1..]) {
                    push_line(&mut output, depth);
                }
            }
            b'}' | b']' => {
                depth = depth.saturating_sub(1);
                if !output.ends_with(['{', '[']) {
                    push_line(&mut output, depth);
                }
                output.push(char::from(*byte));
            }
            b',' => {
                output.push(',');
                push_line(&mut output, depth);
            }
            b':' => output.push_str(": "),
            _ => {}
        }
        if output.len() > limit {
            return None;
        }
    }
    output.push_str(&text[kept_from..]);
    (output.len() <= limit).then_some(output)
}

/// Returns whether the next value is the end of the object or of the array.
fn is_closed(rest: &[u8]) -> bool {
    let next = rest.iter().find(|byte| !byte.is_ascii_whitespace());
    matches!(next, Some(b'}' | b']'))
}

fn push_line(output: &mut String, depth: usize) {
    output.push('\n');
    for _ in 0..depth {
        output.push_str(INDENT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_keeps_its_digits_and_its_order() {
        // The layout is the output of `json.dumps(…, indent=2)` in Python.
        let source =
            r#"{"b":12345678901234567890,"a":[1.10,{"c":"x, \"y\": [z]"}],"d":{ },"e":[]}"#;
        let expected = r#"{
  "b": 12345678901234567890,
  "a": [
    1.10,
    {
      "c": "x, \"y\": [z]"
    }
  ],
  "d": {},
  "e": []
}"#;
        assert_eq!(pretty(source, 1000).unwrap(), expected);
        assert_eq!(pretty(expected, 1000).unwrap(), expected);
        assert_eq!(pretty("\u{feff} \"値\" \n", 1000).unwrap(), "\"値\"");
    }

    #[test]
    fn a_text_without_json_and_a_long_result_have_no_layout() {
        assert_eq!(pretty("{a}", 1000), None);
        assert_eq!(pretty("", 1000), None);
        assert_eq!(pretty("{\"a\":1} {\"a\":2}", 1000), None);
        let nested = format!("{}{}", "[".repeat(1000), "]".repeat(1000));
        assert_eq!(pretty(&nested, 10_000), None);
    }
}
