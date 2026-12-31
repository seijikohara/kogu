use super::*;
use Dialect::{MySql, Postgres, SqlServer, Sqlite, Standard};
use TokenKind::{
    Command, Comment, Identifier, Keyword, Number, Operator, Parameter, QuotedIdentifier,
    Separator, String,
};

const ALL: [Dialect; 5] = [Standard, MySql, Postgres, Sqlite, SqlServer];

fn lex(dialect: Dialect, text: &str) -> Vec<(TokenKind, &str)> {
    let tokens = tokenize(dialect, text);
    tokens.iter().map(|t| (t.kind, t.text(text))).collect()
}

/// Checks the only token of the text.
fn is_one(dialect: Dialect, text: &str, kind: TokenKind) {
    assert_eq!(lex(dialect, text), [(kind, text)], "{dialect:?}");
}

#[test]
fn a_query_gives_one_token_for_each_part() {
    let tokens = lex(Postgres, "select u.name, 1.5e3 FROM users u -- all");
    let expected = [
        (Keyword, "select"),
        (Identifier, "u"),
        (Operator, "."),
        (Identifier, "name"),
        (Operator, ","),
        (Number, "1.5e3"),
        (Keyword, "FROM"),
        (Identifier, "users"),
        (Identifier, "u"),
        (Comment, "-- all"),
    ];
    assert_eq!(tokens, expected);
}

#[test]
fn a_keyword_next_to_a_period_is_a_name() {
    assert_eq!(lex(MySql, "t.order")[2], (Identifier, "order"));
    assert_eq!(lex(Postgres, "date.id")[0], (Identifier, "date"));
}

#[test]
fn a_backslash_escapes_only_where_the_dialect_says() {
    is_one(MySql, r"'it\'s'", String);
    is_one(MySql, r#""it\"s""#, String);
    is_one(Postgres, r"E'it\'s'", String);
    for dialect in [Postgres, Sqlite, SqlServer] {
        is_one(dialect, r"'C:\'", String);
        is_one(dialect, "'it''s'", String);
    }
}

#[test]
fn each_dialect_has_its_own_marks() {
    is_one(MySql, "`a``b`", QuotedIdentifier);
    is_one(MySql, "\"a\"", String);
    is_one(Postgres, "\"a\"\"b\"", QuotedIdentifier);
    is_one(Postgres, "U&\"a\"", QuotedIdentifier);
    is_one(Sqlite, "[a b]", QuotedIdentifier);
    is_one(SqlServer, "[a]]b]", QuotedIdentifier);
    is_one(SqlServer, "N'a'", String);
    is_one(SqlServer, "#temporary", Identifier);
    is_one(MySql, "# comment", Comment);
}

#[test]
fn a_dollar_string_ends_with_the_same_tag() {
    is_one(Postgres, "$$a;'b$$", String);
    is_one(Postgres, "$body$ a $$ b $other$ c $body$", String);
    is_one(Postgres, "$1", Parameter);
    assert_eq!(lex(Postgres, "a$$b"), [(Identifier, "a$$b")]);
}

#[test]
fn a_nested_comment_ends_with_the_outer_mark() {
    for dialect in [Postgres, SqlServer] {
        is_one(dialect, "/* a /* b */ c */", Comment);
    }
    for dialect in [MySql, Sqlite] {
        assert_eq!(lex(dialect, "/* a /* b */ c")[1], (Identifier, "c"));
    }
}

#[test]
fn mysql_needs_a_space_after_two_hyphens() {
    assert_eq!(lex(MySql, "1--1").len(), 4);
    assert_eq!(lex(Postgres, "1--1"), [(Number, "1"), (Comment, "--1")]);
    is_one(MySql, "--", Comment);
}

#[test]
fn a_carriage_return_ends_a_comment() {
    for dialect in ALL {
        assert_eq!(lex(dialect, "-- a\r\nb")[1], (Identifier, "b"));
        assert_eq!(lex(dialect, "-- a\rb")[1], (Identifier, "b"));
    }
}

#[test]
fn the_text_of_a_conditional_comment_is_code() {
    let tokens = lex(MySql, "/*!80000 DROP */ 'a'");
    let expected = [
        (Comment, "/*!80000"),
        (Keyword, "DROP"),
        (Comment, "*/"),
        (String, "'a'"),
    ];
    assert_eq!(tokens, expected);
}

#[test]
fn numbers_and_ranges() {
    for text in ["1", ".5", "1.", "0xFF", "1_000", "1E+10"] {
        is_one(Postgres, text, Number);
    }
    assert_eq!(lex(Postgres, "1..10").len(), 3);
    assert_eq!(lex(Postgres, "1e")[0], (Number, "1"));
    is_one(MySql, "1st", Identifier);
}

#[test]
fn parameters_and_variables() {
    is_one(MySql, "?", Parameter);
    is_one(MySql, "@@global", Parameter);
    is_one(Sqlite, "?12", Parameter);
    is_one(Sqlite, ":name", Parameter);
    is_one(SqlServer, "@name", Parameter);
    // PostgreSQL uses the question mark as an operator of jsonb.
    is_one(Postgres, "?", Operator);
}

#[test]
fn postgres_reads_an_operator_up_to_a_sign_or_a_comment() {
    is_one(Postgres, "<->", Operator);
    is_one(Postgres, "@-", Operator);
    assert_eq!(lex(Postgres, "a=-1")[1], (Operator, "="));
    assert_eq!(lex(Postgres, "a*--b")[2], (Comment, "--b"));
    assert_eq!(lex(Postgres, "a::int")[1], (Operator, "::"));
}

#[test]
fn a_delimiter_ends_a_word() {
    let text = "DELIMITER $$\nBEGIN; END$$\ndelimiter ;\nSELECT 1;";
    let expected = [
        (Command, "DELIMITER $$"),
        (Keyword, "BEGIN"),
        (Operator, ";"),
        (Keyword, "END"),
        (Separator, "$$"),
        (Command, "delimiter ;"),
        (Keyword, "SELECT"),
        (Number, "1"),
        (Separator, ";"),
    ];
    assert_eq!(lex(MySql, text), expected);
}

#[test]
fn go_ends_a_batch_only_alone_in_a_line() {
    let separators = |text: &str| {
        let tokens = lex(SqlServer, text);
        tokens.iter().filter(|(kind, _)| *kind == Separator).count()
    };
    assert_eq!(separators("SELECT 1\n go \nSELECT 2"), 1);
    assert_eq!(separators("SELECT 1\nGO 5 -- five times"), 1);
    assert_eq!(separators("SELECT go FROM t\nGO_ON\n GO x"), 0);
    assert_eq!(separators("'\nGO\n'"), 0);
    assert_eq!(lex(Postgres, "GO"), [(Identifier, "GO")]);
}

#[test]
fn unfinished_text_gives_tokens() {
    for dialect in ALL {
        is_one(dialect, "'abc", String);
        is_one(dialect, "/* abc", Comment);
        assert_eq!(lex(dialect, ""), []);
        assert_eq!(lex(dialect, " \n "), []);
    }
    is_one(Postgres, "$tag$ abc $tag", String);
    is_one(MySql, "'abc\\", String);
    is_one(SqlServer, "[abc", QuotedIdentifier);
}

/// Text with each construct that continues over a line.
const LINES: &str = "SELECT 'a\n''b;' /* c\n/* d */ e */\nFROM \"t\nu\"; -- 'f\n\
    /*!40000 x\n*/ $q$ g\n\nh $q$ GO\nGO\nDELIMITER //\nEND//\n[é\n名]] ]\n$1 @a \\\n'";

#[test]
fn every_prefix_of_the_text_gives_tokens_that_cover_it() {
    for dialect in ALL {
        for (end, _) in LINES.char_indices() {
            let text = &LINES[..end];
            let mut position = 0;
            for token in tokenize(dialect, text) {
                assert!(token.range.start < token.range.end);
                assert!(text[position..token.range.start].trim().is_empty());
                position = token.range.end;
            }
            assert!(text[position..].trim().is_empty());
        }
    }
}

#[test]
fn a_token_without_an_end_is_known() {
    for (text, start) in [("SELECT 'a", 7), ("a /* b", 2), ("\"a", 0)] {
        for dialect in ALL {
            let token = unfinished(dialect, text).unwrap();
            assert_eq!(token.range, start..text.len(), "{text}");
        }
    }
    assert_eq!(unfinished(Postgres, "$$a$").unwrap().kind, String);
    assert_eq!(unfinished(Standard, "SELECT 'a'"), None);
    assert_eq!(unfinished(Standard, ""), None);
}

/// The operators are in the documentation of PostgreSQL, sections 9.3 to 9.21, and in
/// the documentation of `ltree` and `pg_trgm`.
const POSTGRES_OPERATORS: [&str; 34] = [
    "<@", "@>", "~*", "!~", "!~*", "~~", "!~~*", "?|", "?&", "@?", "@@", "<<=", ">>=", "&&", "&<",
    "&>", "<<|", "|>>", "-|-", "<->", "<#>", "#>", "#>>", "#-", "##", "|/", "||/", "^@", "~=",
    "?-|", "?||", "<%", "<<->", "->>",
];

#[test]
fn the_common_form_reads_an_operator_as_postgres() {
    for operator in POSTGRES_OPERATORS {
        let text = format!("a {operator} 'b'");
        assert_eq!(lex(Standard, &text)[1], (Operator, operator), "{text}");
    }
    assert_eq!(lex(Standard, "a#>>'{b}'")[1], (Operator, "#>>"));
    for parameter in ["$1", ":p", "@p", "$p"] {
        for operator in ["#>", "#>>", "#-"] {
            let text = format!("{parameter}{operator}'{{b}}'");
            let expected = [
                (Parameter, parameter),
                (Operator, operator),
                (String, "'{b}'"),
            ];
            assert_eq!(lex(Standard, &text), expected, "{text}");
        }
    }
    assert_eq!(lex(Standard, "a=-1")[1], (Operator, "="));
    assert_eq!(lex(Standard, "a||-b")[1], (Operator, "||-"));
    assert_eq!(lex(Standard, "a*--b")[2], (Comment, "--b"));
    assert_eq!(lex(Standard, "a+/*b*/c")[2], (Comment, "/*b*/"));
    assert_eq!(lex(Standard, "count(*)").len(), 4);
    assert_eq!(lex(Standard, "a.*, b")[2], (Operator, "*"));
}

/// The marks of the other servers end an operator, because a name or a value starts.
#[test]
fn the_common_form_keeps_the_marks_of_the_other_servers() {
    for (text, part) in [
        ("a=`b  c`", (QuotedIdentifier, "`b  c`")),
        ("a=?", (Parameter, "?")),
        ("a<>?", (Parameter, "?")),
        ("a=@b", (Parameter, "@b")),
        ("a>=@@b", (Parameter, "@@b")),
        ("a=# b  c", (Comment, "# b  c")),
    ] {
        assert_eq!(lex(Standard, text)[2], part, "{text}");
    }
    assert_eq!(lex(Standard, "FROM #a")[1], (Identifier, "#a"));
    assert_eq!(lex(Standard, "FROM ##a")[1], (Identifier, "##a"));
    is_one(Standard, "serial#", Identifier);
    is_one(Standard, "@serial#", Parameter);
    // SQL Server permits the mark at the end of a name.
    assert_eq!(lex(SqlServer, "@a#>1")[0], (Parameter, "@a#"));
    assert_eq!(lex(SqlServer, "a#>1")[0], (Identifier, "a#"));
    let tokens = lex(Standard, "DELIMITER //\nSELECT *//");
    assert_eq!(tokens[2..], [(Operator, "*"), (Separator, "//")]);
    let tokens = lex(MySql, "DELIMITER $$\nSELECT @a$$");
    assert_eq!(tokens[2..], [(Parameter, "@a"), (Separator, "$$")]);
}
