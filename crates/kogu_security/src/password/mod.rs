//! The tool that creates passwords and measures the strength of a password.

mod check;
mod create;
#[cfg(test)]
mod tests;

use kogu_tool::{Choice, Control, Field, Group, Info, Input, Problem, Report, Tool, Trigger};

static INFO: Info = Info {
    id: "password",
    name: "Password",
    summary: "Create strong passwords, and measure the strength of a password",
    group: Group::Security,
    keywords: &[
        "passphrase",
        "pin",
        "random",
        "generate",
        "strength",
        "entropy",
        "zxcvbn",
    ],
    icon: "rectangle-ellipsis",
    contacts: None,
};

const CREATE: &str = "create";
const CHECK: &str = "check";
const MODES: &[Choice] = &[Choice::new(CREATE, "Create"), Choice::new(CHECK, "Check")];

const CHARACTERS: &str = "characters";
const WORDS: &str = "words";
const PIN: &str = "pin";
const FORMS: &[Choice] = &[
    Choice::new(CHARACTERS, "Characters"),
    Choice::new(WORDS, "Words"),
    Choice::new(PIN, "PIN"),
];

/// A weak password with a word, a usual replacement of letters, and a year.
const EXAMPLE_PASSWORD: &str = "Sunfl0wer2026";

/// Creates passwords, and measures the strength of a password.
#[derive(Debug)]
pub struct Password;

impl Tool for Password {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn modes(&self) -> &'static [Choice] {
        MODES
    }

    fn fields(&self, input: &Input) -> Vec<Field> {
        if input.mode() == CHECK {
            return vec![Field::secret("source", "Password").hint("Type a password")];
        }
        let mut fields = vec![Field::choice("form", "Form", FORMS)];
        // Each form has another usual length. A shared identifier would keep the length of
        // the previous form.
        match input.choice("form") {
            WORDS => fields.push(Field::number("words", "Words", 7, 3, 20)),
            PIN => fields.push(Field::number("digits", "Digits", 6, 4, 16)),
            _ => fields.extend([
                Field::number("length", "Length", 20, 4, 128),
                Field::switch("has_symbols", "Symbols", true),
                Field::switch("has_digits", "Digits", true),
                Field::switch("avoids_similar", "Avoid 0, O, 1, l, and I", false),
            ]),
        }
        fields.push(Field::number("amount", "Amount", 5, 1, 50));
        fields
    }

    fn trigger(&self, input: &Input) -> Trigger {
        if input.mode() == CHECK {
            Trigger::Live
        } else {
            Trigger::Again { label: "Generate" }
        }
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        control.check()?;
        if input.mode() == CHECK {
            Ok(check::check(input.text("source")))
        } else {
            create::create(input, control)
        }
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        let input = Input::new(mode);
        Some(if mode == CHECK {
            input.with("source", EXAMPLE_PASSWORD)
        } else {
            input
        })
    }
}
