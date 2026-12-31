//! The orders of the lines in a list.

/// An order for the lines of a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Keep,
    Ascending,
    Descending,
    /// The order of the Finder: `file 2` is before `file 10`.
    Natural,
    Shuffle,
    Reverse,
}

/// A part of a line for the natural order. Numbers are before texts.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    /// The number of the digits and the digits, without zeros at the start. The number of
    /// the digits decides first, so a number can have any length.
    Number(usize, String),
    Text(String),
}

/// Changes the order of the lines.
pub fn sort(lines: &mut [&str], order: Order) {
    match order {
        Order::Keep => {}
        Order::Ascending => lines.sort_by_cached_key(|line| (line.to_lowercase(), *line)),
        Order::Descending => {
            sort(lines, Order::Ascending);
            lines.reverse();
        }
        Order::Natural => lines.sort_by_cached_key(|line| (natural_key(line), *line)),
        Order::Shuffle => fastrand::shuffle(lines),
        Order::Reverse => lines.reverse(),
    }
}

fn natural_key(line: &str) -> Vec<Part> {
    let line = line.to_lowercase();
    let bytes = line.as_bytes();
    let parts = bytes.chunk_by(|first, second| first.is_ascii_digit() == second.is_ascii_digit());
    let mut start = 0;
    let parts = parts.map(|part| {
        let text = &line[start..start + part.len()];
        start += part.len();
        if part[0].is_ascii_digit() {
            let digits = text.trim_start_matches('0');
            Part::Number(digits.len(), digits.to_owned())
        } else {
            Part::Text(text.to_owned())
        }
    });
    parts.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(lines: &[&'static str], order: Order) -> Vec<&'static str> {
        let mut lines = lines.to_vec();
        sort(&mut lines, order);
        lines
    }

    #[test]
    fn letters_have_an_order_without_their_case() {
        let lines = ["b", "A", "C", "a", "10", "9", "い", "あ"];
        let expected = ["10", "9", "A", "a", "b", "C", "あ", "い"];
        assert_eq!(sorted(&lines, Order::Ascending), expected);
        let mut expected = expected;
        expected.reverse();
        assert_eq!(sorted(&lines, Order::Descending), expected);
        assert_eq!(sorted(&["b", "a", "c"], Order::Reverse), ["c", "a", "b"]);
        assert_eq!(sorted(&["b", "a"], Order::Keep), ["b", "a"]);
    }

    /// The expected order is the output of `sort -V`.
    #[test]
    fn numbers_have_a_natural_order() {
        let lines = [
            "v1.10.0", "v1.9.2", "file 10", "file 2", "2", "10", "v1.9.10",
        ];
        let expected = [
            "2", "10", "file 2", "file 10", "v1.9.2", "v1.9.10", "v1.10.0",
        ];
        assert_eq!(sorted(&lines, Order::Natural), expected);
        let lines = [
            "a99999999999999999999999",
            "a100000000000000000000000",
            "a007",
            "a8",
        ];
        let expected = [
            "a007",
            "a8",
            "a99999999999999999999999",
            "a100000000000000000000000",
        ];
        assert_eq!(sorted(&lines, Order::Natural), expected);
        assert_eq!(
            sorted(&["値2", "", "値10"], Order::Natural),
            ["", "値2", "値10"]
        );
    }

    #[test]
    fn a_shuffle_keeps_all_lines() {
        let lines: Vec<String> = (0..100).map(|line| line.to_string()).collect();
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        let mut shuffled = lines.clone();
        sort(&mut shuffled, Order::Shuffle);
        assert_ne!(shuffled, lines);
        sort(&mut shuffled, Order::Natural);
        assert_eq!(shuffled, lines);
    }
}
