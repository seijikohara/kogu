use kogu_tool::{
    Clip, Input, Part,
    testing::{complete, run},
};

use super::*;

fn sql(text: &str) -> Input {
    Input::new("").with("source", text)
}

fn notes(report: &Report) -> Vec<&str> {
    let notes = report.parts.iter().filter_map(|part| match part {
        Part::Note(note) => Some(note.text.as_str()),
        _ => None,
    });
    notes.collect()
}

#[test]
fn the_defaults_format_a_statement() {
    let report = run(&Sql, sql("select a from t where b=1;")).unwrap();
    assert_eq!(report.first_text(), "SELECT a\nFROM t\nWHERE b = 1;");
    assert_eq!(report.fact("Statements"), Some("1"));
    assert_eq!(report.fact("Lines"), Some("3"));
    assert!(notes(&report).is_empty());
}

#[test]
fn each_choice_changes_the_result() {
    let text = "SELECT a FROM t WHERE b = 1 AND c = 2";
    let format = |keywords, style| {
        let input = sql(text)
            .with_choice("keywords", keywords)
            .with_choice("style", style);
        run(&Sql, input).unwrap().first_text().to_owned()
    };
    assert_eq!(
        format("lower", "4"),
        "select a\nfrom t\nwhere b = 1\n    and c = 2"
    );
    assert_eq!(format("keep", "compact"), text);
    let input = sql("select 'it\\'s  a'").with_choice("dialect", "mysql");
    let report = run(&Sql, input).unwrap();
    assert_eq!(report.first_text(), "SELECT 'it\\'s  a'");
    assert!(notes(&report).is_empty());
}

#[test]
fn a_text_that_the_dialect_does_not_fit_gives_a_caution() {
    let report = run(&Sql, sql("select 'it\\'s'")).unwrap();
    assert_eq!(notes(&report).len(), 2, "{report:?}");
    let report = run(&Sql, sql("select 1,\n'open")).unwrap();
    let expected =
        "The string that starts in line 2 has no end, so the text after it stays the same.";
    assert_eq!(notes(&report), [expected]);
    assert_eq!(report.first_text(), "SELECT 1, 'open");
}

#[test]
fn a_file_with_a_mark_at_its_start_is_readable() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.sql");
    std::fs::write(&path, "\u{feff}select 1").unwrap();
    let recognition = Sql
        .recognize(Clip::Paths(std::slice::from_ref(&path)))
        .unwrap();
    let report = run(&Sql, recognition.input).unwrap();
    assert_eq!(report.first_text(), "SELECT 1");
    std::fs::write(&path, [0x82, 0xA0]).unwrap();
    let input = Input::new("").with("source", vec![path]);
    let problem = run(&Sql, input).unwrap_err();
    assert_eq!(problem.field, Some("source"));
}

#[test]
fn statements_are_recognized() {
    let describe = |text: &str| {
        let recognition = Sql.recognize(Clip::Text(text))?;
        assert_eq!(recognition.confidence, Confidence::Likely);
        Some(recognition.description)
    };
    for text in [
        "SELECT 1",
        "select * from users",
        "-- all users\nselect u.id, u.name n from users u where id = 1",
        "INSERT INTO t (a) VALUES (1)",
        "update t set a = 1",
        "DELETE FROM t",
        "CREATE TABLE t (id int)",
        "create unique index i on t (a)",
        "WITH a AS (SELECT 1) SELECT * FROM a",
        "alter table t add column a int",
        "SELECT 名前 FROM 表",
    ] {
        assert!(describe(text).is_some(), "{text}");
    }
    for text in [
        "select",
        "Select the best option from the list",
        "Select one from the list",
        "Update your settings",
        "Create a new table for the guests",
        "With best regards",
        "Delete the file",
        "selected from t",
        "{\"select\": 1}",
        "Alter the plan",
    ] {
        assert_eq!(describe(text), None, "{text}");
    }
    assert_eq!(describe("select 1").unwrap(), "SQL statement with SELECT");
    assert_eq!(
        describe("select 1; select 2;").unwrap(),
        "SQL script with 2 statements"
    );
    let long = format!("select 1; {}", "-- 値\n".repeat(100_000));
    assert_eq!(describe(&long).unwrap(), "SQL script");
}

#[test]
fn the_example_shows_a_script_with_all_constructs() {
    let input = complete(&Sql, Sql.example("").unwrap());
    let report = run(&Sql, input).unwrap();
    let expected = "\
WITH recent AS (
  SELECT
    customer_id,
    sum(total) AS spent,
    row_number() OVER (PARTITION BY region ORDER BY sum(total) DESC) AS place
  FROM orders
  WHERE ordered_at >= '2026-01-01'
    AND state IN ('paid', 'shipped')
  GROUP BY customer_id, region
)
SELECT
  c.name,
  r.spent,
  CASE WHEN r.spent > 1000 THEN 'gold' ELSE 'silver' END AS level
FROM recent r
LEFT JOIN customers c ON c.id = r.customer_id -- the customers without a name too
WHERE r.place <= 10
ORDER BY r.spent DESC
LIMIT 20;";
    assert_eq!(report.first_text(), expected, "\n{}", report.first_text());
}
