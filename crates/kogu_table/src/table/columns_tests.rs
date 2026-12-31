use super::*;

fn grid(names: &[&str], rows: &[&[&str]]) -> Grid {
    let mut rows: Vec<Vec<Cell>> = rows
        .iter()
        .map(|row| row.iter().map(|value| Cell::text(*value)).collect())
        .collect();
    convert(&mut rows, names.len());
    Grid {
        names: names.iter().map(|name| (*name).to_owned()).collect(),
        rows,
    }
}

fn column(values: &[&str]) -> Vec<Cell> {
    let rows: Vec<_> = values.iter().map(std::slice::from_ref).collect();
    let grid = grid(&["a"], &rows);
    grid.rows.into_iter().flatten().collect()
}

#[test]
fn a_column_gets_a_type_only_if_all_values_have_it() {
    let number = |text: &str| Cell::number(text);
    assert_eq!(
        column(&["1", "", " 2.50"]),
        [number("1"), Cell::Missing, number("2.50")]
    );
    assert_eq!(
        column(&["True", "false"]),
        [Cell::Boolean(true), Cell::Boolean(false)]
    );
    for texts in [
        ["1", "x"],
        ["007", "1"],
        ["true", "1"],
        ["", ""],
        ["1234567890123456", "1"],
        // A code such as "1E5" is no number, although JSON accepts the syntax.
        ["1E5", "12E3"],
        ["1e5", "1"],
        ["0.12345678901234567890123", "1"],
        ["123456789.123456789", "1"],
        ["１", "２"],
    ] {
        assert_eq!(column(&texts), texts.map(Cell::text));
    }
}

/// A 64-bit number keeps 17 significant digits at most, as in IEEE 754.
#[test]
fn a_number_with_an_exponent_or_a_fraction_keeps_its_value() {
    for text in [
        "1.5E5",
        "1E+5",
        "1e-7",
        "-2.0e3",
        "0.12345678901234567",
        "0.00012345678901234567",
    ] {
        assert_eq!(column(&[text]), [Cell::number(text)]);
    }
}

#[test]
fn the_statistics_describe_each_column() {
    let grid = grid(
        &["id", "price", "day", "at", "name", "none"],
        &[
            &["10", "1", "2026-02-28", "2026-01-01T10:00:00Z", "b", ""],
            &["9", "2.5", "2026-01-31", "2026-01-01 09:00", "", " "],
            &["9", "-3", "", "2026-01-01", "a", ""],
        ],
    );
    let table = statistics(&grid, &Control::default()).unwrap();
    let rows: Vec<Vec<_>> = table
        .rows
        .iter()
        .map(|row| row.iter().map(|cell| cell.text.as_str()).collect())
        .collect();
    let expected = [
        ["id", "Integer", "0", "2", "9", "10"],
        ["price", "Decimal", "0", "3", "-3", "2.5"],
        ["day", "Date", "1", "2", "2026-01-31", "2026-02-28"],
        [
            "at",
            "Date and time",
            "0",
            "3",
            "2026-01-01",
            "2026-01-01T10:00:00Z",
        ],
        ["name", "Text", "1", "2", "a", "b"],
        ["none", "Empty", "3", "0", "", ""],
    ];
    assert_eq!(rows, expected);
}

#[test]
fn the_types_of_json_can_differ_in_a_column() {
    let grid = Grid {
        names: vec!["a".to_owned()],
        rows: vec![vec![Cell::number(1)], vec![Cell::text("x".repeat(100))]],
    };
    let table = statistics(&grid, &Control::default()).unwrap();
    assert_eq!(table.rows[0][1].text, "Mixed");
    let texts = Grid {
        rows: grid.rows[1..].to_vec(),
        ..grid
    };
    let table = statistics(&texts, &Control::default()).unwrap();
    assert_eq!(table.rows[0][4].text, format!("{}…", "x".repeat(60)));
}

#[test]
fn only_a_real_date_is_a_date() {
    for (text, expected) in [
        ("2026-02-28", Type::Date),
        ("2026-02-29", Type::Text),
        ("2026-2-1", Type::Text),
        ("2026-02-28T25:00", Type::Text),
        ("2026-02-28T10:00:00+09:00", Type::DateTime),
        ("+2026-02-2", Type::Text),
        ("値値値値", Type::Text),
    ] {
        assert_eq!(Type::of_text(text), expected, "{text}");
    }
}

#[test]
fn a_selection_changes_the_order_and_the_names() {
    let table = grid(&["id", "Name", "a, b=c"], &[&["1", "x", "y"]]);
    let selected = select(table.clone(), " name=who , \"a, b=c\"=\"d\"\"\", id,").unwrap();
    assert_eq!(selected.names, ["who", "d\"", "id"]);
    let expected = [Cell::text("x"), Cell::text("y"), Cell::number(1)];
    assert_eq!(selected.rows, [expected]);
    assert_eq!(select(table.clone(), " ").unwrap(), table);
    assert_eq!(select(table, "id, id=copy").unwrap().rows[0].len(), 2);
}

#[test]
fn a_wrong_selection_has_a_position() {
    let table = grid(&["id", "name"], &[]);
    let problem = select(table.clone(), "id, mail=x").unwrap_err();
    assert_eq!(problem.message, "The table has no column mail.");
    assert_eq!(problem.hint, "Use the names of the table: id, name.");
    assert_eq!(problem.place, Some(4..10));
    let problem = select(table.clone(), "id, name=id").unwrap_err();
    assert_eq!(problem.message, "Two columns have the name id.");
    assert_eq!(
        select(table.clone(), "id,=x").unwrap_err().place,
        Some(3..5)
    );
    assert!(select(table, "\"id").is_err());
}
