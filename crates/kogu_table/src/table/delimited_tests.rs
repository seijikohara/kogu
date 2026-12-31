use super::*;

fn read(text: &str, separator: u8) -> Vec<(usize, Vec<String>)> {
    let records = Reader::new(text, separator);
    records.map(|record| (record.line, record.values)).collect()
}

/// The values are the output of the module `csv` of Python 3 for the same texts.
#[test]
fn values_follow_the_rules_of_csv() {
    for (text, expected) in [
        ("a,b\n1,2", vec![(1, vec!["a", "b"]), (2, vec!["1", "2"])]),
        ("a,\r\n,b\r\n", vec![(1, vec!["a", ""]), (2, vec!["", "b"])]),
        ("a\rb\r", vec![(1, vec!["a"]), (2, vec!["b"])]),
        (
            "\"a,\"\"b\"\"\n\",c\n\"\",d",
            vec![(1, vec!["a,\"b\"\n", "c"]), (3, vec!["", "d"])],
        ),
        ("a \"b\",c", vec![(1, vec!["a \"b\"", "c"])]),
        ("\"a\"b,c", vec![(1, vec!["ab", "c"])]),
        ("値,👩‍👩‍👧‍👦", vec![(1, vec!["値", "👩‍👩‍👧‍👦"])]),
        ("a", vec![(1, vec!["a"])]),
        ("", vec![]),
    ] {
        let records = read(text, b',');
        let records: Vec<_> = records
            .iter()
            .map(|(line, values)| (*line, values.iter().map(String::as_str).collect()))
            .collect();
        assert_eq!(records, expected, "{text:?}");
    }
}

#[test]
fn blank_lines_are_no_rows() {
    let mut reader = Reader::new("\n\na\r\n\r\n\"\"\n\n", b',');
    let lines: Vec<_> = reader.by_ref().map(|record| record.line).collect();
    assert_eq!(lines, [3, 5]);
    assert_eq!(reader.blank_lines, 4);
}

#[test]
fn a_quotation_mark_without_an_end_has_a_position() {
    let mut reader = Reader::new("a,b\n1,\"2\n3,4", b',');
    assert_eq!(reader.by_ref().count(), 2);
    assert_eq!(reader.open_quote, Some((6, 2)));
}

#[test]
fn the_separator_gives_regular_rows() {
    for (text, expected) in [
        ("a,b\n1,2", Some(b',')),
        ("a\tb\n1,5\t2", Some(b'\t')),
        ("name;price\nA;1,50\nB;2,00", Some(b';')),
        ("a;b\n1,5;2,5", Some(b';')),
        ("a|b,c|d\n1|2|3", Some(b'|')),
        ("\"a;b\",\"c;d\"\n1,2", Some(b',')),
        ("sep=;\na,b;c\n", Some(b';')),
        ("sep=:\na:b\n", Some(b':')),
        ("a\nb", None),
        ("", None),
        ("sep=", None),
        ("sep=値\n", None),
    ] {
        assert_eq!(detect(text), expected, "{text:?}");
    }
}

#[test]
fn one_wrong_row_does_not_change_the_separator() {
    let mut text = "a;x,b,c\n".repeat(50);
    text.push_str("1,2\n");
    assert_eq!(detect(&text), Some(b','));
}

#[test]
fn the_shape_describes_the_start_of_a_long_text() {
    let shape = shape(&"値,2\n".repeat(HEAD), b',');
    assert_eq!((shape.rows, shape.columns), (HEAD_ROWS, 2));
    assert_eq!(shape.regular, shape.rows);
    assert!(!shape.is_complete);
    assert!(super::shape("a,b", b',').is_complete);
}

/// A decimal comma gives each row more values than the header. The header decides for a
/// short text and for a long one.
#[test]
fn the_width_of_the_header_decides() {
    for rows in [1, 5, 25, 150] {
        let text = "a;b;c\n".to_owned() + &"0,5;1,5;2,5\n".repeat(rows);
        assert_eq!(detect(&text), Some(b';'), "{rows}");
        let text = "a,b,c\n".to_owned() + &"1;2,3;4,5;6\n".repeat(rows);
        assert_eq!(detect(&text), Some(b','), "{rows}");
    }
    // A header that fits only one row does not decide.
    let text = "a;b,c\n".to_owned() + &"1,2,3\n".repeat(9) + "1;2\n";
    assert_eq!(detect(&text), Some(b','));
}
