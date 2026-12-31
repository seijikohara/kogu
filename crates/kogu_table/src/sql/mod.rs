//! Formats SQL statements.
//!
//! The lexer and the layout come from Yorozu, the database app of the same author. The
//! crate `sqlformat` changes the text inside the strings `$$…$$` and `E'…'`, and reads
//! `=@name` as an operator.

mod dialect;
mod keywords;
mod layout;
mod lexer;
mod print;
mod recognize;
mod spacing;
mod split;
mod token;

use kogu_tool::{
    Choice, Clip, Confidence, Control, Fact, Field, Group, Info, Input, Language, Problem,
    Recognition, Report, Text, Tone, Tool, format as texts,
};

pub(crate) use dialect::Dialect;
use print::{KeywordCase, Style};
use token::TokenKind;

/// The largest file, in bytes. The formatter keeps the text and all tokens in memory.
const FILE_LIMIT: u64 = 20_000_000;
/// The largest result, in bytes. The window shows no longer text.
const RESULT_LIMIT: usize = 20_000_000;
/// The width of a line, in characters. A longer list has one item in each line.
const LINE_WIDTH: usize = 80;

const DIALECTS: &[Choice] = &[
    Choice::new("standard", "Standard"),
    Choice::new("postgresql", "PostgreSQL"),
    Choice::new("mysql", "MySQL"),
    Choice::new("sqlite", "SQLite"),
    Choice::new("sql-server", "SQL Server"),
];
const KEYWORDS: &[Choice] = &[
    Choice::new("upper", "Uppercase"),
    Choice::new("lower", "Lowercase"),
    Choice::new("keep", "Keep"),
];
const STYLES: &[Choice] = &[
    Choice::new("2", "2 spaces"),
    Choice::new("4", "4 spaces"),
    Choice::new("compact", "Compact"),
];

const EXAMPLE: &str = "with recent as (select customer_id, sum(total) as spent, \
    row_number() over (partition by region order by sum(total) desc) as place from orders \
    where ordered_at >= '2026-01-01' and state in ('paid', 'shipped') group by customer_id, region) \
    select c.name, r.spent, case when r.spent > 1000 then 'gold' else 'silver' end as level \
    from recent r left join customers c on c.id = r.customer_id -- the customers without a name too\n\
    where r.place <= 10 order by r.spent desc limit 20;";

static INFO: Info = Info {
    id: "sql",
    name: "SQL",
    summary: "Format SQL statements",
    group: Group::Data,
    keywords: &[
        "query",
        "beautify",
        "minify",
        "postgresql",
        "mysql",
        "sqlite",
        "sql server",
    ],
    icon: "database",
    contacts: None,
};

/// Formats SQL statements.
pub(crate) struct Sql;

impl Tool for Sql {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn fields(&self, _: &Input) -> Vec<Field> {
        vec![
            Field::content("source", "Statements", Language::Sql)
                .hint("Paste one or more SQL statements"),
            Field::choice("dialect", "Dialect", DIALECTS),
            Field::choice("keywords", "Keywords", KEYWORDS),
            Field::choice("style", "Style", STYLES),
        ]
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        let source = input
            .content("source")
            .text(FILE_LIMIT)
            .map_err(|problem| problem.in_field("source"))?;
        let source = source.trim_start_matches('\u{feff}');
        let dialect = match input.choice("dialect") {
            "postgresql" => Dialect::Postgres,
            "mysql" => Dialect::MySql,
            "sqlite" => Dialect::Sqlite,
            "sql-server" => Dialect::SqlServer,
            _ => Dialect::Standard,
        };
        let style = Style {
            keyword_case: match input.choice("keywords") {
                "lower" => KeywordCase::Lower,
                "keep" => KeywordCase::Preserve,
                _ => KeywordCase::Upper,
            },
            indent: if input.choice("style") == "4" { 4 } else { 2 },
            line_width: LINE_WIDTH,
            is_compact: input.choice("style") == "compact",
        };
        let mut report = Report::new();
        for caution in cautions(dialect, source) {
            report = report.note(Tone::Caution, caution);
        }
        let Some(formatted) = print::format(dialect, source, &style, control)? else {
            return Ok(report.note(
                Tone::Caution,
                "The formatter cannot keep the meaning of the text, so the text stays the same.",
            ).with(Text::new("Statements", source, Language::Sql, "statements")));
        };
        if formatted.text.len() > RESULT_LIMIT {
            let limit = texts::bytes(RESULT_LIMIT as u64);
            return Err(
                Problem::new(format!("The formatted text is larger than {limit}."))
                    .hint("Select the style Compact, or use a part of the text.")
                    .in_field("source"),
            );
        }
        let facts = vec![
            Fact::new("Statements", texts::number(formatted.statements as u64)),
            Fact::new(
                "Lines",
                texts::number(formatted.text.lines().count() as u64),
            ),
            Fact::new("Size", texts::bytes(formatted.text.len() as u64)),
        ];
        Ok(report
            .with(Text::new(
                "Formatted",
                formatted.text,
                Language::Sql,
                "statements",
            ))
            .facts("", facts))
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        match clip {
            Clip::Text(text) => {
                let description = recognize::describe(text)?;
                let input = Input::new("").with("source", text);
                Some(Recognition::new(Confidence::Likely, description, input))
            }
            Clip::Paths([path]) => {
                let extension = path.extension()?;
                extension.eq_ignore_ascii_case("sql").then(|| {
                    let input = Input::new("").with("source", vec![path.clone()]);
                    Recognition::new(Confidence::Likely, "SQL script", input)
                })
            }
            _ => None,
        }
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        Some(Input::new(mode).with("source", EXAMPLE))
    }
}

/// Returns sentences about texts that the dialect reads in an unexpected way.
fn cautions(dialect: Dialect, text: &str) -> Vec<String> {
    let mut cautions = Vec::new();
    if let Some(token) = lexer::unfinished(dialect, text) {
        let what = match token.kind {
            TokenKind::Comment => "comment",
            TokenKind::QuotedIdentifier => "name between quotation marks",
            _ => "string",
        };
        let line = text[..token.range.start].matches('\n').count() + 1;
        let line = texts::number(line as u64);
        cautions.push(format!(
            "The {what} that starts in line {line} has no end, so the text after it stays the same."
        ));
    }
    if dialect == Dialect::Standard && text.contains("\\'") {
        cautions.push(
            "The text contains \\'. Only MySQL reads the backslash as an escape in each string. \
             Select the dialect of the server."
                .to_owned(),
        );
    }
    cautions
}

#[cfg(test)]
#[path = "tool_tests.rs"]
mod tests;
