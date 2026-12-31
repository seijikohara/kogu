use kogu_tool::Part;

use super::*;

fn grid() -> Grid {
    Grid {
        names: vec!["id".to_owned(), "full name".to_owned()],
        rows: vec![
            vec![Cell::number(1), Cell::text("a,b")],
            vec![Cell::number("-2.50"), Cell::text("say \"hi\"\nnow")],
            vec![Cell::Missing, Cell::text("値 ")],
            vec![Cell::number(3), Cell::text("")],
        ],
    }
}

fn one(name: &str, cells: Vec<Cell>) -> Grid {
    Grid {
        names: vec![name.to_owned()],
        rows: cells.into_iter().map(|cell| vec![cell]).collect(),
    }
}

fn text(grid: &Grid, form: &str) -> String {
    let written = write(grid, form, "", usize::MAX, &Control::default()).unwrap();
    assert_eq!(written.rows, grid.rows.len());
    written.text
}

/// The expected texts are the output of the module `csv` of Python 3.
#[test]
fn csv_and_tsv_quote_only_the_values_that_need_it() {
    let expected = "id,full name\n1,\"a,b\"\n-2.50,\"say \"\"hi\"\"\nnow\"\n,値 \n3,\n";
    assert_eq!(text(&grid(), "csv"), expected);
    let expected = "id\tfull name\n1\ta,b\n-2.50\t\"say \"\"hi\"\"\nnow\"\n\t値 \n3\t\n";
    assert_eq!(text(&grid(), "tsv"), expected);
    let gaps = one("a", vec![Cell::Missing, Cell::text("b")]);
    assert_eq!(text(&gaps, "csv"), "a\n\"\"\nb\n");
}

/// The form is the output of `json.dumps(rows, indent=2, ensure_ascii=False)` in Python 3.
/// The numbers keep the digits of the source.
#[test]
fn json_keeps_the_types_and_the_digits() {
    let expected = r#"[
  {
    "id": 1,
    "full name": "a,b"
  },
  {
    "id": -2.50,
    "full name": "say \"hi\"\nnow"
  },
  {
    "id": null,
    "full name": "値 "
  },
  {
    "id": 3,
    "full name": ""
  }
]
"#;
    assert_eq!(text(&grid(), "json"), expected);
    let nested = one("a", vec![Cell::Boolean(true), Cell::Json("[1]".to_owned())]);
    assert_eq!(text(&nested, "json-lines"), "{\"a\":true}\n{\"a\":[1]}\n");
    assert_eq!(text(&one("a", vec![]), "json"), "[]\n");
}

/// Ruby 2.6 reads the texts with `YAML.load`, and returns the values of the table.
#[test]
fn yaml_quotes_each_text_that_looks_like_another_type() {
    let expected = "- id: 1\n  full name: \"a,b\"\n- id: -2.50\n  full name: \"say \\\"hi\\\"\\nnow\"\n- id: null\n  full name: \"値 \"\n- id: 3\n  full name: \"\"\n";
    assert_eq!(text(&grid(), "yaml"), expected);
    let scalar = |value: &str| {
        let text = text(&one("a", vec![Cell::text(value)]), "yaml");
        text["- a: ".len()..].trim_end().to_owned()
    };
    for plain in [
        "Ada Lovelace",
        "ada@example.com",
        "値",
        "a-b",
        "New York (NY)",
    ] {
        assert_eq!(scalar(plain), plain);
    }
    for quoted in [
        "yes",
        "No",
        "NULL",
        "~",
        "1",
        "0x1F",
        "1:30",
        "2026-01-01",
        "a: b",
        "a #b",
        "- a",
        "*a",
        " a",
        "a ",
        "",
        "NaN",
        "!a",
        "%a",
        "=",
        "@a",
    ] {
        assert_eq!(scalar(quoted), format!("\"{quoted}\""));
    }
    assert_eq!(scalar("\u{85}\u{7f}\u{1}"), "\"\\u0085\\u007f\\u0001\"");
    assert_eq!(text(&one("a", vec![]), "yaml"), "[]\n");
}

/// The rules are in the section "Tables" of the specification of GitHub Flavored
/// Markdown.
#[test]
fn markdown_aligns_the_columns_and_escapes_marks() {
    let expected = "\
|    id | full name       |
| ----: | --------------- |
|     1 | a,b             |
| -2.50 | say \"hi\"<br>now |
|       | 値              |
|     3 |                 |
";
    assert_eq!(text(&grid(), "markdown"), expected);
    let marks = one("a_b", vec![Cell::text(r"a|b\ *c* <i> _d_ `e` [f]")]);
    let expected = r"a\|b\\ \*c\* \<i> \_d\_ \`e\` \[f]";
    let text = text(&marks, "markdown");
    assert_eq!(text.lines().last().unwrap(), format!("| {expected} |"));
    assert!(text.starts_with("| a_b "));
}

#[test]
fn html_escapes_marks() {
    let marks = one("<a>", vec![Cell::text("1 < 2 & \"3\"\r\n4")]);
    let expected = "<table>\n  <thead>\n    <tr>\n      <th>&lt;a&gt;</th>\n    </tr>\n  </thead>\n  <tbody>\n    <tr>\n      <td>1 &lt; 2 &amp; \"3\"<br>4</td>\n    </tr>\n  </tbody>\n</table>\n";
    assert_eq!(text(&marks, "html"), expected);
}

/// `sqlite3` runs the statements, and returns the values of the table.
#[test]
fn sql_quotes_names_and_texts() {
    let mut grid = grid();
    grid.names[0] = "order".to_owned();
    grid.rows.truncate(1);
    grid.rows
        .push(vec![Cell::Boolean(true), Cell::text("it's\n")]);
    grid.rows
        .push(vec![Cell::Missing, Cell::Json("{\"a\":1}".to_owned())]);
    let expected = "INSERT INTO my_table (\"order\", \"full name\") VALUES\n  (1, 'a,b'),\n  (TRUE, 'it''s\n'),\n  (NULL, '{\"a\":1}');\n";
    assert_eq!(text(&grid, "sql"), expected);
    let one = one("a\"b", vec![Cell::number(1)]);
    for (name, expected) in [
        ("dbo.users", "dbo.users"),
        (" [my table] ", "[my table]"),
        ("my table", "\"my table\""),
        ("a\" b", "\"a\"\" b\""),
        ("利用者", "\"利用者\""),
    ] {
        let written = write(&one, "sql", name, usize::MAX, &Control::default()).unwrap();
        let expected = format!("INSERT INTO {expected} (\"a\"\"b\") VALUES\n  (1);\n");
        assert_eq!(written.text, expected);
    }
}

#[test]
fn a_statement_has_a_limited_number_of_rows() {
    let grid = one("a", vec![Cell::number(1); 2001]);
    let text = text(&grid, "sql");
    assert_eq!(text.matches("INSERT INTO").count(), 3);
    assert_eq!(text.matches(");\n").count(), 3);
    assert_eq!(text.matches("(1)").count(), 2001);
}

#[test]
fn a_text_above_the_limit_ends_after_a_complete_row() {
    let grid = one("a", vec![Cell::text("bbbb"); 100]);
    for form in [
        "csv",
        "tsv",
        "json",
        "json-lines",
        "yaml",
        "markdown",
        "html",
        "sql",
    ] {
        let written = write(&grid, form, "", 500, &Control::default()).unwrap();
        assert!((1..100).contains(&written.rows), "{form}");
        let few = one("a", vec![Cell::text("bbbb"); written.rows]);
        assert_eq!(written.text, text(&few, form), "{form}");
    }
    let control = Control::default();
    control.cancel();
    assert!(
        write(&grid, "csv", "", 500, &control)
            .unwrap_err()
            .is_canceled()
    );
}

#[test]
fn the_report_has_a_file_for_a_form_without_a_language() {
    let add = |form| {
        let grid = one("a", vec![Cell::text(r"C:\a")]);
        add_to(Report::new(), &grid, form, "", &Control::default()).unwrap()
    };
    let (report, size) = add("csv");
    assert_eq!(size.value, "7 bytes");
    let Part::Download(file) = &report.parts[1] else {
        panic!("{report:?}");
    };
    assert_eq!(file.file_name, "table.csv");
    assert_eq!(file.content.as_ref(), b"a\nC:\\a\n");
    assert_eq!(add("yaml").0.parts.len(), 1);
    assert!(matches!(&add("sql").0.parts[0], Part::Note(note) if note.tone == Tone::Caution));
}
