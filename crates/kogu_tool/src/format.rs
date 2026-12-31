//! Texts for numbers and files.

use std::{path::Path, time::Duration};

/// Returns a number with a separator after each group of three digits.
pub fn number(number: u64) -> String {
    let digits = number.to_string();
    let mut text = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.char_indices() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// Returns a number with its noun, such as `1 line` or `1,204 lines`. The plural of the
/// noun must end with an `s`.
pub fn count(amount: usize, noun: &str) -> String {
    let ending = if amount == 1 { "" } else { "s" };
    format!("{} {noun}{ending}", number(amount as u64))
}

/// Returns an amount of bytes as the Finder does, with 1,000 bytes in a kilobyte.
pub fn bytes(amount: u64) -> String {
    const UNITS: [&str; 6] = ["KB", "MB", "GB", "TB", "PB", "EB"];
    if amount < 1000 {
        return count(usize::try_from(amount).unwrap_or(usize::MAX), "byte");
    }
    let mut value = amount as f64;
    let mut unit = "";
    for next in UNITS {
        value /= 1000.0;
        unit = next;
        // 999.95 would become 1000.0 after the rounding.
        if value < 999.95 {
            break;
        }
    }
    if value < 9.995 {
        format!("{value:.2} {unit}")
    } else {
        format!("{value:.1} {unit}")
    }
}

/// Returns a time, such as `12 ms`, `3.4 s`, or `2 min 5 s`.
pub fn duration(duration: Duration) -> String {
    let milliseconds = duration.as_millis();
    let seconds = (milliseconds + 500) / 1000;
    match milliseconds {
        0 => "< 1 ms".to_owned(),
        1..=999 => format!("{milliseconds} ms"),
        1000..=59_949 => format!("{:.1} s", duration.as_secs_f64()),
        _ if seconds < 3600 => format!("{} min {} s", seconds / 60, seconds % 60),
        _ => format!("{} h {} min", seconds / 3600, seconds % 3600 / 60),
    }
}

/// Returns the last part of a path, or the complete path of a disk.
pub fn file_name(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned());
    name.unwrap_or_else(|| path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_has_groups_of_three_digits() {
        assert_eq!(number(0), "0");
        assert_eq!(number(999), "999");
        assert_eq!(number(1000), "1,000");
        assert_eq!(number(1_234_567), "1,234,567");
        assert_eq!(count(1, "line"), "1 line");
        assert_eq!(count(0, "line"), "0 lines");
        assert_eq!(count(1204, "line"), "1,204 lines");
    }

    #[test]
    fn an_amount_of_bytes_has_the_unit_of_the_finder() {
        assert_eq!(bytes(1), "1 byte");
        assert_eq!(bytes(999), "999 bytes");
        assert_eq!(bytes(1000), "1.00 KB");
        assert_eq!(bytes(9_994), "9.99 KB");
        assert_eq!(bytes(9_996), "10.0 KB");
        assert_eq!(bytes(999_949), "999.9 KB");
        assert_eq!(bytes(999_950), "1.00 MB");
        assert_eq!(bytes(1_500_000_000), "1.50 GB");
        assert_eq!(bytes(u64::MAX), "18.4 EB");
    }

    #[test]
    fn a_time_has_one_or_two_units() {
        assert_eq!(duration(Duration::from_micros(10)), "< 1 ms");
        assert_eq!(duration(Duration::from_millis(12)), "12 ms");
        assert_eq!(duration(Duration::from_millis(3400)), "3.4 s");
        assert_eq!(duration(Duration::from_millis(59_949)), "59.9 s");
        assert_eq!(duration(Duration::from_millis(59_950)), "1 min 0 s");
        assert_eq!(duration(Duration::from_secs(125)), "2 min 5 s");
        assert_eq!(duration(Duration::from_secs(7260)), "2 h 1 min");
    }

    #[test]
    fn a_path_has_a_short_name() {
        assert_eq!(file_name(Path::new("/a/b.txt")), "b.txt");
        assert_eq!(file_name(Path::new("/")), "/");
    }
}
