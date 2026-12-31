//! The tool for unique identifiers.

mod create;
mod read;
mod results;
#[cfg(test)]
mod tests;
mod ulid;

use std::sync::Arc;

use jiff::Timestamp;
use kogu_tool::{
    Choice, Clip, Confidence, Control, Field, Group, Info, Input, Language, Problem, Recognition,
    Report, Text, Tool, Trigger,
};

use crate::clock::{self, Clock};
use read::Identifier;

static INFO: Info = Info {
    id: "uuid",
    name: "UUID",
    summary: "Create and read UUID, ULID, and Nano ID values",
    group: Group::Numbers,
    keywords: &["guid", "ulid", "nanoid", "identifier", "random"],
    icon: "id-card",
    contacts: None,
};

const CREATE: &str = "create";
const READ: &str = "read";
const MODES: &[Choice] = &[Choice::new(CREATE, "Create"), Choice::new(READ, "Read")];

const DEFAULT_AMOUNT: i64 = 5;
const MOST_VALUES: i64 = 1000;
const DEFAULT_LENGTH: i64 = 21;
/// A shorter Nano ID is not unique in a small list.
const LEAST_LENGTH: i64 = 4;
const MOST_LENGTH: i64 = 256;

/// The longest text that the start page reads as an identifier. The form with
/// `urn:uuid:` has 45 characters.
const RECOGNIZED_LENGTH: usize = 45;
/// The number of characters of a UUID without hyphens.
const SIMPLE_LENGTH: usize = 32;
/// The times of a ULID from 2010 to 2100, in seconds. Another text rarely has such a time.
const RECOGNIZED_SECONDS: std::ops::Range<i64> = 1_262_304_000..4_102_444_800;

/// Creates and reads unique identifiers.
#[derive(Debug)]
pub(crate) struct UuidTool {
    /// Returns the present time and the time zone of the user.
    pub(crate) clock: fn() -> Clock,
}

impl Tool for UuidTool {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn modes(&self) -> &'static [Choice] {
        MODES
    }

    fn fields(&self, input: &Input) -> Vec<Field> {
        if input.mode() == READ {
            return vec![
                Field::text("source", "Identifiers", Language::Plain).hint("One value per line"),
            ];
        }
        let amount = Field::number("amount", "Amount", DEFAULT_AMOUNT, 1, MOST_VALUES);
        let form = Field::choice("form", "Form", create::FORMS);
        let kind = Field::choice("kind", "Kind", create::KINDS);
        match input.choice("kind") {
            create::V5 => vec![
                kind,
                form,
                Field::line("namespace", "Namespace")
                    .hint("DNS")
                    .help("Select a name, or type a UUID.")
                    .suggest(create::NAMESPACES)
                    .optional(),
                Field::line("name", "Name").hint("Such as www.example.com"),
            ],
            create::ULID => vec![kind, amount],
            create::NANO => vec![
                kind,
                amount,
                Field::number(
                    "length",
                    "Length",
                    DEFAULT_LENGTH,
                    LEAST_LENGTH,
                    MOST_LENGTH,
                ),
            ],
            _ => vec![kind, amount, form],
        }
    }

    fn trigger(&self, input: &Input) -> Trigger {
        // A name always creates the same value.
        if input.mode() == READ || input.choice("kind") == create::V5 {
            Trigger::Live
        } else {
            Trigger::Again { label: "Generate" }
        }
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        let clock = (self.clock)();
        if input.mode() == READ {
            return results::read(input.text("source"), &clock, control)
                .map_err(|problem| problem.in_field("source"));
        }
        let kind = input.choice("kind");
        let form = input.choice("form");
        let values = if kind == create::V5 {
            let value = create::named(input.text("namespace"), input.text("name"))?;
            vec![create::write(value, form)]
        } else {
            let number = |id| usize::try_from(input.number(id)).unwrap_or_default();
            let (amount, length) = (number("amount"), number("length"));
            create::values(kind, amount, length, form, clock.now, control)?
        };
        let choice = create::KINDS.iter().find(|choice| choice.id == kind);
        let title = choice.map_or("Identifiers", |choice| choice.label);
        Ok(Report::new().with(Text::new(
            title,
            values.join("\n"),
            Language::Plain,
            "identifiers",
        )))
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Text(text) = clip else {
            return None;
        };
        if text.len() > RECOGNIZED_LENGTH {
            return None;
        }
        let identifier = Identifier::read(text)?;
        let time = identifier.time();
        let is_recent = |time: Timestamp| RECOGNIZED_SECONDS.contains(&time.as_second());
        let confidence = match identifier {
            Identifier::Nano => return None,
            Identifier::Ulid(_) if time.is_some_and(is_recent) => Confidence::Likely,
            Identifier::Ulid(_) => return None,
            // A checksum also has 32 hexadecimal digits.
            Identifier::Uuid(_) if text.len() == SIMPLE_LENGTH => {
                if !identifier.has_known_version() {
                    return None;
                }
                Confidence::Possible
            }
            Identifier::Uuid(_) => Confidence::Certain,
        };
        let mut description = identifier.kind();
        if let Some(time) = time {
            let date = time.to_zoned_datetime((self.clock)().zone).date();
            description.push_str(&format!(", {}", clock::date(date)));
        }
        let input = Input::new(READ).with("source", text);
        Some(Recognition::new(confidence, description, input))
    }

    fn receive(&self, text: &Arc<str>) -> Option<Input> {
        Some(Input::new(READ).with("source", text))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        let input = Input::new(mode);
        Some(if mode == READ {
            // The test vectors of RFC 9562, and the example of the specification of ULID.
            input.with(
                "source",
                "017f22e2-79b0-7cc3-98c4-dc0c0c07398f\nc232ab00-9414-11ec-b3c8-9f6bdeced846\n\
                 01ARZ3NDEKTSV4RRFFQ69G5FAV",
            )
        } else {
            input.with_choice("kind", create::V7)
        })
    }
}
