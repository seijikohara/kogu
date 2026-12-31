//! The tool that shows the characters of a text.

mod findings;
mod names;

use kogu_tool::{
    Cell, Choice, Clip, Column, Confidence, Control, Fact, Field, Group, Info, Input, Language,
    Problem, Recognition, Report, Table, Tone, Tool, format,
};
use unicode_normalization::UnicodeNormalization as _;
use unicode_segmentation::UnicodeSegmentation as _;

use crate::outcome;
use findings::{Finding, Reason};

static INFO: Info = Info {
    id: "characters",
    name: "Characters",
    summary: "Inspect characters, and find invisible ones",
    group: Group::Text,
    keywords: &[
        "unicode",
        "utf-8",
        "utf-16",
        "code point",
        "invisible",
        "zero width",
        "bidi",
        "homoglyph",
        "emoji",
        "nfc",
        "nfd",
        "nfkc",
        "normalize",
        "count",
    ],
    icon: "scan-text",
    contacts: None,
};

const KEEP: &str = "keep";
const FORMS: &[Choice] = &[
    Choice::new(KEEP, "Keep"),
    Choice::new("nfc", "NFC"),
    Choice::new("nfd", "NFD"),
    Choice::new("nfkc", "NFKC"),
    Choice::new("nfkd", "NFKD"),
];

/// The number of characters in each table.
const CHARACTERS_LIMIT: usize = 2_000;
/// The longest text that the start page recognizes by its length, in code points.
const SHORT_LENGTH: usize = 10;
/// The part of a text that the start page examines, in bytes.
const RECOGNIZED_START: usize = 65_536;

/// Shows the characters of a text.
#[derive(Debug)]
pub struct Characters;

impl Tool for Characters {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn fields(&self, _: &Input) -> Vec<Field> {
        vec![
            Field::text("source", "Text", Language::Plain).hint("Type or paste a text"),
            Field::choice("form", "Unicode form", FORMS),
            Field::switch("removes_invisible", "Remove invisible characters", false),
        ]
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        run(input, control)
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Text(text) = clip else {
            return None;
        };
        let start = &text[..text.floor_char_boundary(RECOGNIZED_START)];
        let has = |reason| {
            let mut findings = findings::find(start).into_iter();
            findings.any(|finding| finding.reason == reason)
        };
        let input = Input::new("").with("source", text);
        if has(Reason::Direction) {
            let description = "Text with characters that change its direction";
            return Some(Recognition::new(Confidence::Likely, description, input));
        }
        if has(Reason::Invisible) {
            let description = "Text with invisible characters";
            return Some(Recognition::new(Confidence::Likely, description, input));
        }
        let length = text.chars().take(SHORT_LENGTH + 1).count();
        let description = match (length, text.chars().next()) {
            (1, Some(character)) => {
                let code_point = names::code_point(character);
                format!("{}, {code_point}", names::name(character))
            }
            (length, _) if length <= SHORT_LENGTH => format::count(length, "character"),
            _ => return None,
        };
        Some(Recognition::new(Confidence::Possible, description, input))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        // The first word has a Cyrillic letter, and the second one a space without a width.
        let text = "p\u{430}ypal ex\u{200b}ample ｶﾞ e\u{301} 👩\u{200d}💻";
        Some(Input::new(mode).with("source", text))
    }
}

fn run(input: &Input, control: &Control) -> Result<Report, Problem> {
    let source = outcome::read(input, "source")?;
    let findings = findings::find(&source);
    control.check()?;
    let mut report = Report::new();
    for note in notes(&findings) {
        report = report.note(Tone::Caution, note);
    }

    let form = input.choice("form");
    let removes = input.is_on("removes_invisible");
    if form != KEEP || removes {
        let removed = if removes {
            findings::remove(&source, &findings)
        } else {
            source.clone()
        };
        let changed: String = match form {
            "nfc" => removed.nfc().collect(),
            "nfd" => removed.nfd().collect(),
            "nfkc" => removed.nfkc().collect(),
            "nfkd" => removed.nfkd().collect(),
            _ => removed,
        };
        control.check()?;
        if changed == source {
            report = report.note(Tone::Good, "The text needs no change.");
        }
        let title = "Changed text";
        outcome::push_text(&mut report, title, changed, Language::Plain, "text");
    }

    let count = |number: usize| format::number(number as u64);
    let mut facts = vec![Fact::new(
        "Characters",
        count(source.graphemes(true).count()),
    )];
    control.check()?;
    let code_points = source.chars().count();
    facts.extend([
        Fact::new("Code points", count(code_points)),
        Fact::new("UTF-8", format::count(source.len(), "byte")),
        Fact::new(
            "UTF-16",
            format::count(source.encode_utf16().count(), "code unit"),
        ),
        Fact::new("Lines", count(source.lines().count())),
        Fact::new("Words", count(source.unicode_words().count())),
    ]);
    control.check()?;
    report = report.facts("Length", facts);
    if !findings.is_empty() {
        report.push(finding_table(&source, &findings));
    }
    report.push(character_table(&source, code_points));
    Ok(report)
}

/// Returns a sentence for each type of a finding.
fn notes(findings: &[Finding]) -> Vec<String> {
    let count = |is_type: fn(Reason) -> bool| {
        let findings = findings.iter().filter(|finding| is_type(finding.reason));
        findings.count()
    };
    let amount = |number: usize, one: &str, many: &str| match number {
        1 => format!("The text contains 1 {one}."),
        _ => format!(
            "The text contains {} {many}.",
            format::number(number as u64)
        ),
    };
    let mut notes = Vec::new();
    let directions = count(|reason| reason == Reason::Direction);
    if directions > 0 {
        notes.push(amount(
            directions,
            "character that changes the direction of the text",
            "characters that change the direction of the text",
        ));
    }
    let invisible = count(|reason| reason == Reason::Invisible);
    if invisible > 0 {
        notes.push(amount(
            invisible,
            "invisible character",
            "invisible characters",
        ));
    }
    let spaces = count(|reason| reason == Reason::Space);
    if spaces > 0 {
        notes.push(amount(spaces, "special space", "special spaces"));
    }
    let lookalikes = count(|reason| matches!(reason, Reason::Lookalike(_)));
    if lookalikes > 0 {
        notes.push(amount(
            lookalikes,
            "letter that looks like another letter",
            "letters that look like other letters",
        ));
    }
    notes
}

/// Returns the title of a table that can contain only the first characters.
fn limited_title(title: &str, length: usize) -> String {
    if length > CHARACTERS_LIMIT {
        let limit = format::number(CHARACTERS_LIMIT as u64);
        format!("{title} (the first {limit})")
    } else {
        title.to_owned()
    }
}

fn finding_table(text: &str, findings: &[Finding]) -> Table {
    let (mut line, mut column, mut position) = (1_usize, 1_usize, 0);
    let number = |number: usize| Cell::ordered(format::number(number as u64), number as f64);
    let rows = findings.iter().take(CHARACTERS_LIMIT).map(|finding| {
        for character in text[position..finding.offset].chars() {
            column += 1;
            if character == '\n' {
                (line, column) = (line + 1, 1);
            }
        }
        position = finding.offset;
        let reason = match finding.reason {
            Reason::Invisible => "Invisible".to_owned(),
            Reason::Space => "Special space".to_owned(),
            Reason::Direction => "Changes the direction".to_owned(),
            Reason::Lookalike(shape) => format!("Looks like \"{shape}\""),
        };
        vec![
            number(line),
            number(column),
            code_point_cell(finding.character),
            Cell::from(names::name(finding.character)),
            Cell::from(reason).tone(Tone::Caution),
        ]
    });
    Table {
        title: limited_title("Characters to check", findings.len()),
        rows: rows.collect(),
        columns: vec![
            Column::number("Line"),
            Column::number("Column"),
            Column::code("Code point"),
            Column::new("Name"),
            Column::new("Reason"),
        ],
    }
}

fn code_point_cell(character: char) -> Cell {
    Cell::ordered(
        names::code_point(character),
        f64::from(u32::from(character)),
    )
}

fn character_table(text: &str, length: usize) -> Table {
    let characters = text.chars().take(CHARACTERS_LIMIT).enumerate();
    let rows = characters.map(|(index, character)| {
        let mut buffer = [0; 4];
        let bytes: Vec<_> = character
            .encode_utf8(&mut buffer)
            .bytes()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        vec![
            Cell::ordered(format::number(index as u64 + 1), index as f64),
            Cell::from(names::shape(character)),
            code_point_cell(character),
            Cell::from(names::name(character)),
            Cell::from(names::category(character)),
            Cell::from(bytes.join(" ")),
        ]
    });
    Table {
        title: limited_title("Characters", length),
        rows: rows.collect(),
        columns: vec![
            Column::number("Position"),
            Column::new("Character"),
            Column::code("Code point"),
            Column::new("Name"),
            Column::new("Type"),
            Column::code("UTF-8"),
        ],
    }
}

#[cfg(test)]
mod tests;
