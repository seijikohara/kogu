use super::*;
use Dialect::{MySql, Postgres, SqlServer, Sqlite, Standard};

const ALL: [Dialect; 5] = [Standard, MySql, Postgres, Sqlite, SqlServer];
const STYLE: Style = Style {
    keyword_case: KeywordCase::Upper,
    indent: 4,
    line_width: 80,
    is_compact: false,
};
const COMPACT: Style = Style {
    is_compact: true,
    ..STYLE
};

fn print(dialect: Dialect, text: &str, style: &Style) -> String {
    let result = format(dialect, text, style, &Control::default());
    result.unwrap().expect("the tokens stay").text
}

fn check_style(dialect: Dialect, text: &str, style: &Style, expected: &str) {
    let result = print(dialect, text, style);
    assert_eq!(result, expected, "\n{result}");
    let again = print(dialect, &result, style);
    assert_eq!(again, result, "the second run changed the text\n{again}");
}

fn check(dialect: Dialect, text: &str, expected: &str) {
    check_style(dialect, text, &STYLE, expected);
}

#[test]
fn clauses_start_lines() {
    check(
        Postgres,
        "select a,b from t u left join v on u.id=v.id and v.x>1 where a between 1 and 2 and (b=1 or c=2) order by a limit 5 offset 2;",
        "SELECT a, b\nFROM t u\nLEFT JOIN v ON u.id = v.id\n    AND v.x > 1\nWHERE a BETWEEN 1 AND 2\n    AND (b = 1 OR c = 2)\nORDER BY a\nLIMIT 5 OFFSET 2;",
    );
}

#[test]
fn a_long_list_has_one_item_in_each_line() {
    check(
        MySql,
        "SELECT DISTINCT first_column_of_the_table, COUNT(*) AS number_of_rows, t.*, second_column, -1 FROM t",
        "SELECT DISTINCT\n    first_column_of_the_table,\n    COUNT(*) AS number_of_rows,\n    t.*,\n    second_column,\n    -1\nFROM t",
    );
}

#[test]
fn the_options_of_a_query_stay_in_its_first_line() {
    let list = "first_column_of_the_table, second_column_of_the_table, third_column_of_the_table";
    let items = "\n    first_column_of_the_table,\n    second_column_of_the_table,\n    third_column_of_the_table\nFROM t";
    for start in [
        "SELECT TOP (10) PERCENT",
        "SELECT TOP 5",
        "SELECT DISTINCT",
        "SELECT",
    ] {
        check(
            SqlServer,
            &format!("{start} {list} FROM t"),
            &format!("{start}{items}"),
        );
    }
    let start = "SELECT DISTINCT ON (a, b)";
    check(
        Postgres,
        &format!("{start} {list} FROM t"),
        &format!("{start}{items}"),
    );
    check(
        SqlServer,
        "select a from t with(nolock) cross apply f(a) order by a offset 5 rows fetch next 5 rows only option (recompile)",
        "SELECT a\nFROM t WITH (nolock)\nCROSS APPLY f(a)\nORDER BY a\nOFFSET 5 ROWS FETCH NEXT 5 ROWS ONLY\nOPTION (recompile)",
    );
}

#[test]
fn a_long_subquery_and_a_with_clause_have_their_own_lines() {
    check(
        Postgres,
        "with a as (select 1), b as (select 2) select * from a where id in (select id from b) and x = (select max(some_long_column) from another_table where c = 1)",
        "WITH a AS (\n    SELECT 1\n),\nb AS (\n    SELECT 2\n)\nSELECT *\nFROM a\nWHERE id IN (SELECT id FROM b)\n    AND x = (\n        SELECT max(some_long_column)\n        FROM another_table\n        WHERE c = 1\n    )",
    );
}

#[test]
fn changes_and_definitions() {
    check(
        MySql,
        "insert into t(a,b) values (1,2),(3,4) on duplicate key update a=values(a)",
        "INSERT INTO t(a, b)\nVALUES\n    (1, 2),\n    (3, 4)\nON DUPLICATE KEY UPDATE a = VALUES (a)",
    );
    check(
        Postgres,
        "update t set a=1,b=2 where c=3 returning *",
        "UPDATE t\nSET a = 1, b = 2\nWHERE c = 3\nRETURNING *",
    );
    check(
        Postgres,
        "delete from t where a=1",
        "DELETE FROM t\nWHERE a = 1",
    );
    check(
        MySql,
        "create table t (id int primary key, name varchar(10) not null) engine=InnoDB",
        "CREATE TABLE t (\n    id INT PRIMARY KEY,\n    name VARCHAR(10) NOT NULL\n) engine = InnoDB",
    );
}

#[test]
fn a_long_case_has_one_branch_in_each_line() {
    check(
        Postgres,
        "select case when a then 1 else 2 end from t",
        "SELECT CASE WHEN a THEN 1 ELSE 2 END\nFROM t",
    );
    check(
        Postgres,
        "select case when first_condition = 1 and b = 2 then 'first result' when second_condition then 'second result' else 'c' end from t",
        "SELECT CASE\n        WHEN first_condition = 1 AND b = 2 THEN 'first result'\n        WHEN second_condition THEN 'second result'\n        ELSE 'c'\n    END\nFROM t",
    );
}

#[test]
fn comments_stay_at_their_position() {
    check(
        Postgres,
        "-- first\nselect a, -- the a\n  b /* the b */\n-- before from\nfrom t -- end\n;\n\n\n\nselect 1 -- last",
        "-- first\nSELECT\n    a, -- the a\n    b /* the b */\n    -- before from\nFROM t -- end\n;\n\nSELECT 1 -- last",
    );
}

#[test]
fn the_case_of_names_types_and_functions_stays() {
    check(
        SqlServer,
        "select [select], Date as Value from dbo.Users",
        "SELECT [select], Date AS Value\nFROM dbo.Users",
    );
    let options = Style {
        keyword_case: KeywordCase::Lower,
        ..STYLE
    };
    assert_eq!(
        print(MySql, "SELECT A FROM T", &options),
        "select A\nfrom T"
    );
    let options = Style {
        keyword_case: KeywordCase::Preserve,
        indent: 2,
        line_width: 10,
        ..STYLE
    };
    assert_eq!(
        print(MySql, "Select A, Bcd fROM T", &options),
        "Select\n  A,\n  Bcd\nfROM T"
    );
}

#[test]
fn a_body_keeps_its_lines() {
    let text = "create procedure p()\nbegin\n  select  1;\nend";
    check(
        MySql,
        text,
        "CREATE PROCEDURE p()\nBEGIN\n  SELECT  1;\nEND",
    );
    let text = "DELIMITER //\ncreate procedure p() begin select 1; end//\nDELIMITER ;\nselect 1;\n";
    check(
        MySql,
        text,
        "DELIMITER //\nCREATE PROCEDURE p() BEGIN SELECT 1; END//\nDELIMITER ;\nSELECT 1;\n",
    );
    check(
        SqlServer,
        "select 1\ngo\nselect 2\nGO 2\n",
        "SELECT 1\ngo\nSELECT 2\nGO 2\n",
    );
}

#[test]
fn white_space_with_a_meaning_stays() {
    // PostgreSQL joins two strings only over a line break.
    check(Postgres, "SELECT 'a'\n'b'", "SELECT 'a'\n'b'");
    // MySQL reads the name of a function only without a space.
    check(
        MySql,
        "SELECT count (1), count(1)",
        "SELECT count (1), count(1)",
    );
    check(
        MySql,
        "SELECT 1 - -1, - -1, a-1",
        "SELECT 1 - -1, - -1, a - 1",
    );
    check(
        Postgres,
        "SELECT a::int, b[1], c->>'d', e.f, ARRAY[1, 2]",
        "SELECT a::int, b[1], c->>'d', e.f, ARRAY[1, 2]",
    );
}

#[test]
fn a_merge_has_one_branch_in_each_line() {
    check(
        SqlServer,
        "merge into t using s on t.a=s.a and t.b=1 when matched then update set b=1,c=2 when not matched then insert (a) values (1);",
        "MERGE INTO t\nUSING s ON t.a = s.a\n    AND t.b = 1\nWHEN MATCHED THEN UPDATE SET b = 1, c = 2\nWHEN NOT MATCHED THEN INSERT (a) VALUES (1);",
    );
}

#[test]
fn a_statement_after_a_declaration_has_its_own_lines() {
    check(
        SqlServer,
        "declare  @a int=1;\nselect @a from t where c=@a;",
        "DECLARE @a int = 1;\nSELECT @a\nFROM t\nWHERE c = @a;",
    );
    check(
        Postgres,
        "alter   table t\tadd x int",
        "ALTER TABLE t ADD x int",
    );
    let text = "ALTER TABLE t\n  ADD x  int,\n  ADD y int";
    check(Postgres, text, text);
}

#[test]
fn the_common_form_accepts_the_marks_of_each_server() {
    check(
        Standard,
        "select [First  Name], `a  b`, \"c  d\", arr[1], $$it's  $$, :id, @x, 'a''  b' from #t # it's  a\nwhere a=?;\n# don't\nselect 1",
        "SELECT\n    [First  Name],\n    `a  b`,\n    \"c  d\",\n    arr[1],\n    $$it's  $$,\n    :id,\n    @x,\n    'a''  b'\nFROM #t # it's  a\nWHERE a = ?;\n# don't\nSELECT 1",
    );
    check(
        Standard,
        "select name, status, date from users where type=1",
        "SELECT name, status, date\nFROM users\nWHERE type = 1",
    );
    check(
        Standard,
        "begin; update t set a=1; commit;",
        "BEGIN;\nUPDATE t\nSET a = 1;\nCOMMIT;",
    );
}

#[test]
fn a_compact_statement_has_one_line() {
    check_style(
        Postgres,
        "select a,\n  b\nfrom t -- all\nwhere c in (\n 1, 2)\n;\n\n\nselect 'a'\n'b';",
        &COMPACT,
        "SELECT a, b FROM t -- all\nWHERE c IN (1, 2);\nSELECT 'a'\n'b';",
    );
    check_style(
        MySql,
        "create procedure p()\nbegin\n  select  1;\nend",
        &COMPACT,
        "CREATE PROCEDURE p() BEGIN SELECT 1; END",
    );
}

/// A deep or a long text must not need more than linear time and memory.
#[test]
fn a_repetitive_text_ends() {
    const REPEATS: usize = 20_000;
    for part in [
        "(",
        "(select ",
        "case when ",
        "left ",
        "+",
        "$",
        "a,",
        "with a as (",
        "[",
        "/*",
        "#",
        "@",
        "=@",
        "?",
    ] {
        let text = format!("select {}", part.repeat(REPEATS));
        for dialect in ALL {
            let result = Printer::format(dialect, &text, &STYLE, &Control::default()).unwrap();
            assert!(result.text.len() < text.len() * 500, "{part}");
        }
    }
}

#[test]
fn a_canceled_run_ends() {
    let control = Control::default();
    control.cancel();
    let problem = format(Standard, "SELECT 1", &STYLE, &control).unwrap_err();
    assert!(problem.is_canceled());
}

/// Statements with constructs that a formatter can break.
const SAMPLES: [&str; 16] = [
    "SELECT a<@b, c^@d, e#>>'{f}', g ?# h\n, i ?| j, k||-l, m!=-1, =`n  o`, p=? ##q, r##s, t#-u",
    "SELECT a=# b\n, c=@@d, e<?, ?||f, h=#i, j# k, @>l, @?m, *`n`, ~@o, |/p, 1#>-2, q###",
    "SELECT a FROM t WHERE b = 'x' -- end\n AND c = 1 /* d\n e */ OR f",
    "SELECT CASE a WHEN 1 THEN (SELECT 1 FROM b) END, ((1 + 2) * -3) FROM (SELECT * FROM (SELECT 1) x) y;;",
    "INSERT INTO t SELECT * FROM u UNION ALL SELECT 1; DELETE t FROM t JOIN u USING (a)",
    "SELECT a, /* b */ /* c */ -- d\n -- e\n f FROM g",
    "SELECT EXTRACT(year FROM a), SUM(b) OVER (PARTITION BY c ORDER BY d ROWS BETWEEN 1 PRECEDING AND CURRENT ROW) FROM e",
    "CREATE TABLE a.t (a int DEFAULT (1), -- b\n c text REFERENCES u (d) ON DELETE SET NULL); CREATE VIEW v AS SELECT 1",
    "SELECT ')' , \"(\", $$a;b$$, `c`, [d], @e, :f, ?, $1 FROM g",
    "SELECT ) END END ) FROM ( ( CASE , , WHEN",
    "SELECT 1 GO\nGO\nSELECT 2 -- GO\nGO 3\n",
    "/*!40101 SET NAMES utf8 */; /*!50000 SELECT */ 1",
    "MERGE INTO t USING s ON a = b WHEN MATCHED THEN DELETE; BEGIN; COMMIT",
    "SELECT a<-1, b<@c, d- -e, f--g\n, h*/*i*/j, k!=~l, 1..2, .5+.5",
    "WITH RECURSIVE a (b) AS (VALUES (1) UNION SELECT b + 1 FROM a) SELECT * FROM a FOR UPDATE",
    "DELIMITER ;;\nSELECT 1; SELECT 2;;\nDELIMITER ;\nSELECT # x\n 'a' 'b' 'c'",
];

#[test]
fn the_formatter_keeps_the_tokens_of_each_text_and_prefix() {
    let narrow = Style {
        line_width: 20,
        ..STYLE
    };
    for dialect in ALL {
        for sample in SAMPLES {
            for (end, _) in sample.char_indices().chain([(sample.len(), ' ')]) {
                let text = &sample[..end];
                for style in [narrow, COMPACT] {
                    let result = Printer::format(dialect, text, &style, &Control::default());
                    let result = result.unwrap().text;
                    assert!(
                        has_same_tokens(dialect, text, &result),
                        "{dialect:?}\n{text}\n--\n{result}"
                    );
                }
            }
        }
    }
}

/// PostgreSQL reads `< @` as two operators. The operators are in its documentation,
/// sections 9.7 and 9.16.
#[test]
fn the_common_form_keeps_the_operators_of_postgres() {
    for (text, expected) in [
        ("tags <@ array['a']", "tags <@ array['a']"),
        ("name ~* 'x'", "name ~* 'x'"),
        ("name !~* 'x'", "name !~* 'x'"),
        ("j ?| '{b}'", "j ?| '{b}'"),
        ("a <<= b", "a <<= b"),
        ("a#>>'{b}'", "a#>>'{b}'"),
        ("a #>> '{b}'", "a #>> '{b}'"),
        ("a #- '{b}'", "a #- '{b}'"),
        ("$1#>>'{a}'", "$1#>>'{a}'"),
        (":p#>'{a}'", ":p#>'{a}'"),
        ("a->$1#>>'{b}'", "a->$1#>>'{b}'"),
        ("a <-> b < 1", "a <-> b < 1"),
        ("a @@ b", "a @@ b"),
        ("a=-1", "a = -1"),
        ("a||-b", "a||-b"),
        ("f(b=>1)", "f(b => 1)"),
    ] {
        let text = format!("select {text}, count(*), t.* from t");
        let expected = format!("SELECT {expected}, count(*), t.*\nFROM t");
        check(Standard, &text, &expected);
    }
}

/// `<@b` is an operator with a name in PostgreSQL, and a comparison with a variable in
/// SQL Server. Both servers read the text without a space.
#[test]
fn an_ambiguous_mark_stays_next_to_its_name() {
    check(Standard, "select a<@end", "SELECT a <@end");
    check(Standard, "select a^@b", "SELECT a^@b");
    check(Standard, "select a <@ b", "SELECT a <@ b");
    check(Standard, "select a=@end", "SELECT a = @end");
    // MySQL reads "#" as the start of a comment, and PostgreSQL reads "?#".
    check(Standard, "select a ?# b\nfrom t", "SELECT a ?# b\nFROM t");
}

/// The user can select a dialect that does not fit. The operators keep their form.
#[test]
fn no_dialect_divides_the_operators_of_the_text() {
    const OPERATORS: [&str; 18] = [
        "?|", "?&", "<@", "@>", "~*", "!~", "!~*", "<<=", "&&", "@@", "=>", "<->", "|/", "||-",
        "=~", "#>", "#>>", "#-",
    ];
    for dialect in ALL {
        for operator in OPERATORS {
            for text in [
                format!("select a {operator} b"),
                format!("select \"a\"{operator}(b)"),
                format!("select \"a\"{operator}'{{b}}'"),
                format!("select (a){operator}'{{b}}'"),
            ] {
                let result = print(dialect, &text, &STYLE);
                assert!(result.contains(operator), "{dialect:?}\n{text}\n{result}");
            }
        }
        check(dialect, "select a=-1", "SELECT a = -1");
    }
}
