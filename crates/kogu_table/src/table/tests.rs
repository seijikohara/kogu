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
