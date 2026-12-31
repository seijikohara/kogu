//! The formats of a table on the clipboard and in a file.

use kogu_tool::{Cell, Table};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// Values with a tab between them. Spreadsheet apps accept the format.
    Tabs,
    Csv,
    Markdown,
}

/// Returns the rows with the numbers in `rows`, in the same order.
pub fn write(table: &Table, rows: &[u32], format: Format, has_header: bool) -> String {
    let mut text = String::new();
    if has_header {
        let titles = table.columns.iter().map(|column| column.title.as_str());
        write_row(&mut text, titles.map(|title| (title, false)), format);
        if format == Format::Markdown {
            text.push('|');
            for column in &table.columns {
                text.push_str(if column.is_number {
                    " ---: |"
                } else {
                    " --- |"
                });
            }
            text.push('\n');
        }
    }
    for row in rows {
        let row = &table.rows[*row as usize];
        // A row without a value must have the same number of columns.
        let values = table.columns.iter().enumerate().map(|(index, column)| {
            let value = row.get(index).map_or("", |cell: &Cell| cell.text.as_str());
            (value, column.is_code)
        });
        write_row(&mut text, values, format);
    }
    text
}

fn write_row<'a>(text: &mut String, values: impl Iterator<Item = (&'a str, bool)>, format: Format) {
    if format == Format::Markdown {
        text.push('|');
        for (value, is_code) in values {
            text.push(' ');
            write_markdown(text, value, is_code);
            text.push_str(" |");
        }
    } else {
        let separator = if format == Format::Csv { ',' } else { '\t' };
        for (index, (value, _)) in values.enumerate() {
            if index > 0 {
                text.push(separator);
            }
            write_value(text, value, separator);
        }
    }
    text.push('\n');
}

/// Writes a value with the rules of RFC 4180.
fn write_value(text: &mut String, value: &str, separator: char) {
    if value.contains([separator, '"', '\n', '\r']) {
        text.push('"');
        text.push_str(&value.replace('"', "\"\""));
        text.push('"');
    } else {
        text.push_str(value);
    }
}

/// Writes a cell of GitHub Flavored Markdown. A cell has one line.
fn write_markdown(text: &mut String, value: &str, is_code: bool) {
    let value = value.replace("\r\n", "\n").replace('|', "\\|");
    if is_code && !value.trim().is_empty() {
        // The marks around a code must be longer than the marks in the code.
        let runs = value.split(|character| character != '`').map(str::len);
        let marks = "`".repeat(runs.max().unwrap_or_default() + 1);
        let space = if marks.len() > 1 { " " } else { "" };
        let line = value.replace(['\n', '\r'], " ");
        text.extend([&marks, space, &line, space, &marks]);
    } else {
        text.push_str(&value.replace(['\n', '\r'], "<br>"));
    }
}

#[cfg(test)]
mod tests {
    use kogu_tool::Column;

    use super::*;

    fn table() -> Table {
        let row = |name: &str, code: &str, size: &str| vec![name.into(), code.into(), size.into()];
        Table {
            title: "Files".to_owned(),
            columns: vec![
                Column::new("Name"),
                Column::code("Code"),
                Column::number("Size"),
            ],
            rows: vec![
                row("one", "a|b", "1"),
                row("two, \"2\"", "`x`", "2,000"),
                row("a\nb\tc", "", ""),
                vec!["short".into()],
            ],
        }
    }

    #[test]
    fn a_format_keeps_all_values() {
        let table = table();
        assert_eq!(
            write(&table, &[1, 0], Format::Csv, true),
            "Name,Code,Size\n\"two, \"\"2\"\"\",`x`,\"2,000\"\none,a|b,1\n"
        );
        assert_eq!(
            write(&table, &[2, 3], Format::Tabs, false),
            "\"a\nb\tc\"\t\t\nshort\t\t\n"
        );
        assert_eq!(
            write(&table, &[0, 1, 2], Format::Markdown, true),
            "| Name | Code | Size |\n| --- | --- | ---: |\n\
             | one | `a\\|b` | 1 |\n\
             | two, \"2\" | `` `x` `` | 2,000 |\n\
             | a<br>b\tc |  |  |\n"
        );
    }
}
