//! The tool that converts numbers between bases.

mod float;
mod parse;
#[cfg(test)]
mod tests;
mod whole;

use kogu_tool::{
    Choice, Clip, Confidence, Control, Field, Group, Info, Input, Problem, Recognition, Report,
    Tone, Tool,
};
use parse::Number;

static INFO: Info = Info {
    id: "number-base",
    name: "Number Base",
    summary: "Convert numbers between bases, and show their bits",
    group: Group::Numbers,
    keywords: &[
        "binary",
        "octal",
        "hexadecimal",
        "decimal",
        "two's complement",
        "ieee 754",
        "float",
    ],
    icon: "hash",
    contacts: None,
};

const BASES: &[Choice] = &[
    Choice::new("detect", "Detect"),
    Choice::new("2", "2, binary"),
    Choice::new("8", "8, octal"),
    Choice::new("10", "10, decimal"),
    Choice::new("16", "16, hexadecimal"),
    Choice::new("36", "36"),
];
const WIDTHS: &[Choice] = &[
    Choice::new("any", "Any size"),
    Choice::new("8", "8 bits"),
    Choice::new("16", "16 bits"),
    Choice::new("32", "32 bits"),
    Choice::new("64", "64 bits"),
    Choice::new("128", "128 bits"),
];

/// The longest text that the start page reads as a number.
const RECOGNIZED_LENGTH: usize = 128;
/// The longest number in a description.
const DESCRIBED_LENGTH: usize = 40;

/// Converts numbers between bases.
#[derive(Debug)]
pub(crate) struct NumberBase;

impl Tool for NumberBase {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn fields(&self, input: &Input) -> Vec<Field> {
        let mut fields = vec![
            Field::line("source", "Number").hint("Such as 255, 0xff, 0b1010, or 3.14"),
            Field::choice("base", "Base", BASES),
            Field::choice("width", "Size", WIDTHS),
        ];
        if input.choice("width").parse::<u64>().is_ok() {
            fields.push(Field::switch("is_signed", "Signed", false));
        }
        fields
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        control.check()?;
        let base = input.choice("base").parse().ok();
        let number = parse::read(input.text("source"), base)
            .map_err(|problem| problem.in_field("source"))?;
        Ok(match number {
            Number::Whole {
                value,
                base,
                reading,
            } => {
                let mut report = Report::new();
                if !reading.is_empty() {
                    report = report.note(Tone::Plain, reading);
                }
                let width = input.choice("width").parse().ok();
                whole::describe(report, &value, base, width, input.is_on("is_signed"))
            }
            Number::Fraction(text) => float::describe(&text),
        })
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Text(text) = clip else {
            return None;
        };
        if text.len() > RECOGNIZED_LENGTH || !text.bytes().all(|c| c.is_ascii_alphanumeric()) {
            return None;
        }
        let input = Input::new("").with("source", text);
        if text.bytes().all(|c| c.is_ascii_digit()) {
            let confidence = Confidence::Possible;
            return Some(Recognition::new(confidence, "Decimal number", input));
        }
        let name = match text.get(..2)?.to_ascii_lowercase().as_str() {
            "0x" => "Hexadecimal",
            "0b" => "Binary",
            "0o" => "Octal",
            _ => return None,
        };
        let Ok(Number::Whole { value, .. }) = parse::read(text, None) else {
            return None;
        };
        let value = value.to_string();
        let description = if value.len() > DESCRIBED_LENGTH {
            format!("{name} number")
        } else {
            format!("{name} number, {value}")
        };
        Some(Recognition::new(Confidence::Likely, description, input))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        Some(Input::new(mode).with("source", "0x1F9F0"))
    }
}
