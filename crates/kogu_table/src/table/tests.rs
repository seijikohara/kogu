use kogu_tool::{
    Part, Table,
    testing::{complete, run},
};

use super::*;

fn source(text: &str) -> Input {
    Input::new("").with("source", text)
}

fn report(text: &str) -> Report {
    run(&TableTool, source(text)).unwrap()
}

fn notes(report: &Report) -> Vec<&str> {
    let notes = report.parts.iter().filter_map(|part| match part {
        Part::Note(note) => {
            assert_eq!(note.tone, Tone::Caution);
            Some(note.text.as_str())
        }
        _ => None,
    });
    notes.collect()
}

fn tables(report: &Report) -> Vec<&Table> {
    let tables = report.parts.iter().filter_map(|part| match part {
        Part::Table(table) => Some(table),
        _ => None,
    });
    tables.collect()
}

#[test]
fn csv_gives_a_table_a_text_and_statistics() {
    let report = report("id;name\n10;Ada\n9;Ben\n");
    let [rows, statistics] = tables(&report)[..] else {
        panic!("{report:?}");
    };
    assert_eq!(rows.columns[0], kogu_tool::Column::number("id"));
    assert_eq!(rows.columns[1], kogu_tool::Column::new("name"));
    assert_eq!(rows.rows[1][0].order, Some(9.0));
    assert_eq!(statistics.rows.len(), 2);
    assert_eq!(
        report.first_text(),
        "[\n  {\n    \"id\": 10,\n    \"name\": \"Ada\"\n  },\n  {\n    \"id\": 9,\n    \"name\": \"Ben\"\n  }\n]\n"
    );
    assert_eq!(report.fact("Rows"), Some("2"));
    assert_eq!(report.fact("Columns"), Some("2"));
    assert_eq!(report.fact("Separator"), Some("Semicolon"));
    assert!(notes(&report).is_empty());
}

#[test]
fn the_fields_change_the_result() {
    let input = source("1,a\n2,b")
        .with("has_header", false)
        .with("columns", "column_2=name, column_1")
        .with("table", "people")
        .with_choice("to", "sql");
    let report = run(&TableTool, input.clone()).unwrap();
    let expected = "INSERT INTO people (name, column_1) VALUES\n  ('a', 1),\n  ('b', 2);\n";
    assert_eq!(report.first_text(), expected);
    let input = input.with_choice("separator", "tab").with("columns", "");
    let report = run(&TableTool, input).unwrap();
    assert_eq!(report.fact("Columns"), Some("1"));
    let problem = run(&TableTool, source("a,b\n1,2").with("columns", "c")).unwrap_err();
    assert_eq!(problem.field, Some("columns"));
    let ids = |input: &Input| {
        let fields = TableTool.fields(input).into_iter();
        fields.map(|field| field.id).collect::<Vec<_>>()
    };
    assert!(!ids(&complete(&TableTool, Input::new(""))).contains(&"table"));
    assert!(ids(&Input::new("").with_choice("to", "sql")).contains(&"table"));
}

#[test]
fn json_and_json_lines_give_the_same_table() {
    for text in [
        "[{\"a\": 1, \"b\": null}, {\"a\": 2}]",
        "{\"a\": 1, \"b\": null}\n{\"a\": 2}",
        "[[\"a\", \"b\"], [1, null], [2, null]]",
    ] {
        let input = source(text).with_choice("to", "csv");
        let report = run(&TableTool, input).unwrap();
        assert_eq!(report.first_text(), "a,b\n1,\n2,\n", "{text}");
        assert_eq!(report.fact("Form"), Some("JSON"));
    }
    let problem = run(&TableTool, source("[{\"a\" 1}]")).unwrap_err();
    assert_eq!(problem.field, Some("source"));
    assert_eq!(problem.place, Some(6..7));
}

#[test]
fn uneven_rows_give_their_lines() {
    let report = report("a,b\n1,2\n\n3\n\"4\n\",5,6\n7,8\n");
    assert_eq!(
        notes(&report),
        [
            "2 rows do not have 2 values: lines 4, 5. The missing values are empty.",
            "1 column has a new name, because the name was empty or not unique.",
        ]
    );
    assert_eq!(report.fact("Blank lines"), Some("1"));
    let table = tables(&report)[0];
    let titles: Vec<_> = table
        .columns
        .iter()
        .map(|column| column.title.as_str())
        .collect();
    assert_eq!(titles, ["a", "b", "column_3"]);
    assert!(table.rows.iter().all(|row| row.len() == 3));
}

#[test]
fn many_lines_have_a_short_list() {
    assert_eq!(list(&[1234], "line"), "line 1,234");
    assert_eq!(list(&[1, 2, 3, 4, 5], "line"), "lines 1, 2, 3, 4, 5");
    assert_eq!(
        list(&[1, 2, 3, 4, 5, 6, 7], "item"),
        "items 1, 2, 3, 4, 5, and 2 more"
    );
}

#[test]
fn equal_and_empty_names_become_different() {
    let header = ["a", "", " a ", "a_2", "a"].map(Cell::text);
    let (names, changes) = name_columns(&header, 6);
    assert_eq!(names, ["a", "column_2", "a_2", "a_2_2", "a_3", "column_6"]);
    assert_eq!(changes, 5);
}

/// The first characters are in the page "CSV Injection" of OWASP.
#[test]
fn a_formula_gives_a_caution_and_stays() {
    let text = "a,b\n1,\"=HYPERLINK(\"\"http://example.com\"\")\"\n2,@x\n-3,-\n4,-1.5\n";
    let input = source(text).with_choice("to", "csv");
    let report = run(&TableTool, input).unwrap();
    assert_eq!(report.first_text(), text);
    assert_eq!(
        notes(&report),
        [
            "2 values start with =, +, -, or @: lines 2, 3. A spreadsheet can run such a value as \
             a formula. The first one is in the column b. Kogu does not change the values."
        ]
    );
    for text in ["-", "- ", "+1.5", "-1e3", "", "a=b", "値"] {
        assert!(!is_formula(text), "{text}");
    }
    for text in ["=1+1", "+81-90", "-1+2", "\t=1", "@a"] {
        assert!(is_formula(text), "{text}");
    }
}

#[test]
fn a_file_shows_its_encoding() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.csv");
    let (bytes, ..) = encoding_rs::SHIFT_JIS.encode("名前,都市\n佐藤 陽菜,札幌市\n");
    std::fs::write(&path, &bytes).unwrap();
    let recognition = TableTool
        .recognize(Clip::Paths(std::slice::from_ref(&path)))
        .unwrap();
    assert_eq!(recognition.description, "CSV file");
    let report = run(&TableTool, recognition.input.clone()).unwrap();
    assert_eq!(report.fact("Encoding"), Some("Shift_JIS"));
    assert_eq!(tables(&report)[0].columns[0].title, "名前");
    std::fs::write(&path, "a,\"b").unwrap();
    let problem = run(&TableTool, recognition.input).unwrap_err();
    assert_eq!((problem.field, problem.place), (Some("source"), None));
}

#[test]
fn a_wrong_text_is_a_problem() {
    let problem = run(&TableTool, source("\u{feff}a,\"b")).unwrap_err();
    assert_eq!(problem.message, "The quotation mark in line 1 has no end.");
    assert_eq!(problem.place, Some(5..6));
    assert!(run(&TableTool, source(" \n")).is_err());
    let problem = run(&TableTool, source(&",".repeat(COLUMN_LIMIT))).unwrap_err();
    assert_eq!(
        problem.message,
        "The table has more than 1,000 columns: 1,001."
    );
    let control = Control::default();
    control.cancel();
    let input = complete(&TableTool, source("a,b"));
    assert!(TableTool.run(&input, &control).unwrap_err().is_canceled());
}

#[test]
fn only_the_first_rows_are_in_the_window() {
    let text = "a\n".to_owned() + &"1\n".repeat(SHOWN_ROWS + 1);
    let input = source(&text).with_choice("to", "csv");
    let report = run(&TableTool, input).unwrap();
    assert_eq!(tables(&report)[0].rows.len(), SHOWN_ROWS);
    assert_eq!(
        notes(&report),
        ["The table shows the first 100,000 of 100,001 rows."]
    );
    assert_eq!(report.first_text(), text);
}

#[test]
fn regular_rows_are_recognized() {
    let describe = |text: &str| {
        let recognition = TableTool.recognize(Clip::Text(text))?;
        Some((recognition.confidence, recognition.description))
    };
    let likely = |text: &str| Some((Confidence::Likely, text.to_owned()));
    let possible = |text: &str| Some((Confidence::Possible, text.to_owned()));
    assert_eq!(describe("a,b\n1,2"), likely("CSV, 2 columns, 1 row"));
    assert_eq!(
        describe("a\tb\tc\n1\t2\t3\n4\t5\t6"),
        likely("TSV, 3 columns, 2 rows")
    );
    let long = "a;b\n".repeat(1_000_000);
    assert_eq!(
        describe(&long),
        likely("Table with the separator ;, 2 columns")
    );
    assert_eq!(
        describe("Hello, Ada\nBye, Ben"),
        possible("CSV, 2 columns, 1 row")
    );
    assert_eq!(describe("[{\"a\": 1}]"), possible("Table in JSON"));
    for text in [
        "a,b",
        "a\nb",
        "a,b\n1",
        "{\"a\": 1}",
        "[1, 2]",
        "a,b\n1,\"2",
    ] {
        assert_eq!(describe(text), None, "{text}");
    }
}

/// The module `csv` of Python 3 writes the same values.
#[test]
fn a_separated_text_keeps_its_values() {
    let text = "a,b,c,d\nTRUE, 5 ,1.50,\nFalse,6,2E+3, \n";
    let input = source(text).with_choice("to", "csv");
    let report = run(&TableTool, input.clone()).unwrap();
    assert_eq!(report.first_text(), text);
    let [rows, statistics] = tables(&report)[..] else {
        panic!("{report:?}");
    };
    // The types decide only about the side and the order.
    assert!(rows.columns[1].is_number);
    assert_eq!(rows.rows[0][1].order, Some(5.0));
    let texts: Vec<_> = rows.rows[0].iter().map(|cell| cell.text.as_str()).collect();
    assert_eq!(texts, ["TRUE", " 5 ", "1.50", ""]);
    let types: Vec<_> = statistics.rows.iter().map(|row| &row[1].text).collect();
    assert_eq!(types, ["Boolean", "Integer", "Decimal", "Empty"]);
    let report = run(&TableTool, input.with_choice("to", "tsv")).unwrap();
    assert_eq!(report.first_text(), text.replace(',', "\t"));
    let report = run(&TableTool, source(text).with_choice("to", "json-lines")).unwrap();
    assert!(
        report
            .first_text()
            .starts_with(r#"{"a":true,"b":5,"c":1.50,"#)
    );
}

#[test]
fn a_repeated_key_gives_a_caution() {
    let report = report("[{\"a\": 1, \"b\": {\"c\": 1, \"c\": 2}},\n {\"a\": 1,\n \"a\": null}]");
    assert_eq!(
        notes(&report),
        ["The key a occurs again in the same object on line 3. The result uses the last value."]
    );
    let report = self::report("{\"a\":1,\"a\":2,\"b\":1,\"b\":2,\"b\":3}\n{\"a\":1}");
    assert_eq!(
        notes(&report),
        [
            "3 keys occur again in the same object. The first one is a on line 1. The result uses \
             the last value."
        ]
    );
}

#[test]
fn a_formula_in_a_name_gives_a_caution() {
    let expected = |column| {
        format!(
            "1 column name starts with =, +, -, or @. A spreadsheet can run such a name as a \
             formula. The first one is column {column}. Kogu does not change the names."
        )
    };
    let text = "a,\"=HYPERLINK(\"\"http://example.com\"\")\"\n1,2\n";
    assert_eq!(notes(&report(text)), [expected(2)]);
    assert_eq!(notes(&report("[{\"@a\": 1}]")), [expected(1)]);
    let report = run(&TableTool, source("a,b\n1,2").with("columns", "b, a==1+1")).unwrap();
    assert_eq!(notes(&report), [expected(2)]);
    let report = run(&TableTool, source(text).with("columns", "a")).unwrap();
    assert!(notes(&report).is_empty());
}

#[test]
fn a_mark_at_the_start_does_not_hide_json() {
    let report = report("\u{feff}[{\"a\": 1}]");
    assert_eq!(report.fact("Form"), Some("JSON"));
    assert_eq!(report.fact("Rows"), Some("1"));
    let problem = run(&TableTool, source("\u{feff}[{\"a\" 1}]")).unwrap_err();
    assert_eq!(problem.place, Some(9..10));
    let recognition = TableTool.recognize(Clip::Text("\u{feff}[{\"a\": 1}]"));
    assert_eq!(recognition.unwrap().description, "Table in JSON");
    let recognition = TableTool.recognize(Clip::Text("\u{feff}a,b\n1,2"));
    assert_eq!(recognition.unwrap().description, "CSV, 2 columns, 1 row");
}

/// The line below the header is in the section "Tables" of the specification of GitHub
/// Flavored Markdown.
#[test]
fn code_and_markdown_are_no_separated_tables() {
    for text in [
        "let a = 1;\nlet b = 2;\nlet c = 3;",
        "f(a, b);\r\ng(c, d);\r\n",
        "| a | b |\n|---|:-:|\n| 1 | 2 |",
        "a | b\n--- | ---\n1 | 2",
        "| a, b |\n| --- |\n| c, d |",
    ] {
        assert_eq!(TableTool.recognize(Clip::Text(text)), None, "{text}");
    }
    for text in ["a;b\n1;\n2;", "a|b\n1|-", "a\tb\n-\t-\n1\t2", "a;b;\n1;2;"] {
        assert!(TableTool.recognize(Clip::Text(text)).is_some(), "{text}");
    }
}
