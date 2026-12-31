//! The tool that changes the case and the width of letters.

mod width;
mod words;

use kogu_tool::{
    Cell, Choice, Column, Control, Fact, Field, Group, Info, Input, Language, Problem, Report,
    Table, Tone, Tool, format,
};

use crate::outcome::{self, ROWS_LIMIT};
use words::{capitalize, join};

static INFO: Info = Info {
    id: "letter-case",
    name: "Letter Case",
    summary: "Change the case and the width of letters",
    group: Group::Text,
    keywords: &[
        "camelcase",
        "pascalcase",
        "snake_case",
        "kebab-case",
        "uppercase",
        "lowercase",
        "capitalize",
        "title",
        "full width",
        "half width",
        "hiragana",
        "katakana",
        "zenkaku",
        "hankaku",
    ],
    icon: "case-sensitive",
    contacts: None,
};

const ALL: &str = "all";
const FORMS: &[Choice] = &[
    Choice::new(ALL, "All forms"),
    Choice::new("camel", "camelCase"),
    Choice::new("pascal", "PascalCase"),
    Choice::new("snake", "snake_case"),
    Choice::new("constant", "CONSTANT_CASE"),
    Choice::new("kebab", "kebab-case"),
    Choice::new("train", "Train-Case"),
    Choice::new("dot", "dot.case"),
    Choice::new("path", "path/case"),
    Choice::new("title", "Title Case"),
    Choice::new("sentence", "Sentence case"),
    Choice::new("upper", "UPPERCASE"),
    Choice::new("lower", "lowercase"),
    Choice::new("half", "Half width"),
    Choice::new("full", "Full width"),
    Choice::new("hiragana", "Hiragana"),
    Choice::new("katakana", "Katakana"),
];
/// The number of forms at the end of the list that change only Japanese text and signs.
const WIDTH_FORMS: usize = 4;
/// The number of lines between two checks for a canceled run.
const CHECK_INTERVAL: usize = 1_024;

/// Changes the case and the width of letters.
#[derive(Debug)]
pub struct LetterCase;

impl Tool for LetterCase {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn fields(&self, _: &Input) -> Vec<Field> {
        vec![
            Field::text("source", "Text", Language::Plain).hint("Type names or a text"),
            Field::choice("form", "Form", FORMS),
        ]
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        let source = outcome::read(input, "source")?;
        let (source, has_mark) = outcome::split_mark(&source);
        let mut report = outcome::note_mark(Report::new(), has_mark);
        let form = input.choice("form");
        if form == ALL {
            return all_forms(report, source, control);
        }
        let mut result = String::with_capacity(source.len());
        for (index, line) in source.split_inclusive('\n').enumerate() {
            if index % CHECK_INTERVAL == 0 {
                control.check()?;
            }
            // The spaces at both ends of a line stay.
            let text = line.trim();
            let start = line.len() - line.trim_start().len();
            result.push_str(&line[..start]);
            result.push_str(&convert(text, form));
            result.push_str(&line[start + text.len()..]);
        }
        let choice = FORMS.iter().find(|choice| choice.id == form);
        let title = choice.map_or("Result", |choice| choice.label);
        outcome::push_text(&mut report, title, result, Language::Plain, "text");
        Ok(report)
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        Some(Input::new(mode).with("source", "parseHTTPResponse"))
    }
}

/// Returns a line in another form.
fn convert(text: &str, form: &str) -> String {
    let lower = |_, word: &str| word.to_lowercase();
    let capital = |_, word: &str| capitalize(word);
    match form {
        "camel" => join(text, "", |index, word| match index {
            0 => word.to_lowercase(),
            _ => capitalize(word),
        }),
        "pascal" => join(text, "", capital),
        "snake" => join(text, "_", lower),
        "constant" => join(text, "_", |_, word| word.to_uppercase()),
        "kebab" => join(text, "-", lower),
        "train" => join(text, "-", capital),
        "dot" => join(text, ".", lower),
        "path" => join(text, "/", lower),
        "title" => words::title(text),
        "sentence" => words::sentence(text),
        "upper" => text.to_uppercase(),
        "lower" => text.to_lowercase(),
        "half" => width::half(text),
        "full" => width::full(text),
        "hiragana" => width::hiragana(text),
        "katakana" => width::katakana(text),
        _ => text.to_owned(),
    }
}

/// Returns a line in each form. The forms for Japanese are only useful for a text with
/// other characters than ASCII.
fn all_forms(mut report: Report, source: &str, control: &Control) -> Result<Report, Problem> {
    let forms = &FORMS[1..];
    let forms = if source.is_ascii() {
        &forms[..forms.len() - WIDTH_FORMS]
    } else {
        forms
    };
    let mut lines = source
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty());
    let (first, second) = (lines.next(), lines.next());
    let Some(first) = first else {
        return Ok(report.note(Tone::Plain, "The text contains only spaces."));
    };
    let Some(second) = second else {
        let facts = forms
            .iter()
            .map(|form| Fact::new(form.label, convert(first, form.id)));
        return Ok(report.facts("Forms", facts.collect()));
    };
    let mut rows = Vec::new();
    for (index, line) in [first, second].into_iter().chain(lines).enumerate() {
        if index % CHECK_INTERVAL == 0 {
            control.check()?;
        }
        if index == ROWS_LIMIT {
            let limit = format::number(ROWS_LIMIT as u64);
            let text = format!(
                "The table contains only the first {limit} lines. Select one form for the \
                 complete text."
            );
            report = report.note(Tone::Caution, text);
            break;
        }
        let forms = forms.iter().map(|form| Cell::from(convert(line, form.id)));
        rows.push(std::iter::once(Cell::from(line)).chain(forms).collect());
    }
    let titles = forms.iter().map(|form| Column::code(form.label));
    report.push(Table {
        title: "Forms".to_owned(),
        columns: std::iter::once(Column::code("Text"))
            .chain(titles)
            .collect(),
        rows,
    });
    Ok(report)
}

#[cfg(test)]
mod tests;
