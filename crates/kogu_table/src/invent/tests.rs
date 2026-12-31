use kogu_tool::{
    Part, Table,
    testing::{complete, run},
};

use super::*;

fn input(columns: &[(&str, &str)]) -> Input {
    let pairs: Vec<_> = columns
        .iter()
        .map(|(name, kind)| Pair::new(*name, *kind))
        .collect();
    Input::new("").with("columns", pairs).with("seed", "a")
}

fn table(report: &Report) -> &Table {
    let table = report.parts.iter().find_map(|part| match part {
        Part::Table(table) => Some(table),
        _ => None,
    });
    table.unwrap()
}

#[test]
fn an_empty_form_creates_rows() {
    let report = run(&TestData, Input::new("")).unwrap();
    let text = report.first_text();
    assert!(text.starts_with("id,name,email,created_at\n1,"), "{text}");
    assert_eq!(text.lines().count(), 21);
    assert_eq!(table(&report).rows.len(), 20);
    assert_eq!(report.fact("Rows"), Some("20"));
}

#[test]
fn a_seed_creates_the_same_rows() {
    let first = run(&TestData, Input::new("")).unwrap();
    let second = run(&TestData, Input::new("")).unwrap();
    assert_ne!(first.first_text(), second.first_text());
    let seed = first.fact("Seed").unwrap();
    let again = run(&TestData, Input::new("").with("seed", seed)).unwrap();
    assert_eq!(again, first);
}

/// The text is the output of the first version. A person can store a seed, so a later
/// version must create the same rows.
#[test]
fn a_seed_has_the_same_rows_in_each_version() {
    let input = input(EXAMPLE_COLUMNS).with("rows", 2);
    let report = run(&TestData, input).unwrap();
    let expected = "\
id,name,email,city,plan,amount,active,joined,code
1001,Kira Norwood,kira.norwood1@example.org,Raleigh,business,499.64,true,2026-08-08,IRZ-1194
1002,Felix Dalton,felix.dalton2@example.net,Boston,free,135.00,false,2026-02-25,HOR-6691
";
    assert_eq!(report.first_text(), expected);
}

#[test]
fn another_column_or_row_changes_no_value() {
    let few = run(
        &TestData,
        input(&[("a", "integer 1..1000000"), ("b", "name")]),
    )
    .unwrap();
    let columns = [
        ("a", "integer 1..1000000"),
        ("b", "name"),
        ("c", "last name"),
    ];
    let many = run(&TestData, input(&columns).with("rows", 300)).unwrap();
    for (few, many) in table(&few).rows.iter().zip(&table(&many).rows) {
        assert_eq!(few[..], many[..2]);
        assert!(many[1].text.ends_with(&many[2].text));
    }
}

#[test]
fn a_long_table_shows_its_start() {
    let report = run(&TestData, input(&[("a", "id")]).with("rows", 1200)).unwrap();
    assert_eq!(table(&report).rows.len(), SHOWN_ROWS);
    assert_eq!(report.first_text().lines().count(), 1201);
    let Part::Note(note) = &report.parts[0] else {
        panic!("{report:?}");
    };
    assert_eq!(note.text, "The table shows the first 200 of 1,200 rows.");
}

#[test]
fn sql_has_the_name_of_the_table() {
    let input = input(&[("a", "id")])
        .with("rows", 1)
        .with("table", "users")
        .with_choice("to", "sql");
    let report = run(&TestData, input.clone()).unwrap();
    assert_eq!(
        report.first_text(),
        "INSERT INTO users (a) VALUES\n  (1);\n"
    );
    let has_table = |input: &Input| {
        let input = complete(&TestData, input.clone());
        TestData
            .fields(&input)
            .iter()
            .any(|field| field.id == "table")
    };
    assert!(has_table(&input));
    assert!(!has_table(&Input::new("")));
}

#[test]
fn a_wrong_column_has_its_name() {
    let problem = run(&TestData, input(&[("a", "id"), ("b", "colour")])).unwrap_err();
    assert_eq!(problem.message, "Column b: The type colour does not exist.");
    assert_eq!(problem.field, Some("columns"));
    let problem = run(&TestData, input(&[("a", "id"), ("a", "name")])).unwrap_err();
    assert_eq!(problem.message, "Two columns have the name a.");
    let names: Vec<_> = (0..=COLUMN_LIMIT).map(|index| index.to_string()).collect();
    let columns: Vec<_> = names.iter().map(|name| (name.as_str(), "id")).collect();
    assert!(run(&TestData, input(&columns)).is_err());
    let control = Control::default();
    control.cancel();
    let input = complete(&TestData, Input::new(""));
    assert!(TestData.run(&input, &control).unwrap_err().is_canceled());
}
