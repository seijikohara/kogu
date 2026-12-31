//! The tool that reads, checks, and creates JSON Web Tokens.

mod algorithm;
mod create;
mod json;
mod key;
mod public;
mod read;
#[cfg(test)]
mod tests;
mod token;

use kogu_tool::{
    Choice, Clip, Confidence, Control, Field, Group, Info, Input, Language, Problem, Recognition,
    Report, Tool,
};

use crate::clock::Clock;

static INFO: Info = Info {
    id: "jwt",
    name: "JSON Web Token",
    summary: "Read, check, and create JSON Web Tokens",
    group: Group::Security,
    keywords: &[
        "jwt", "jws", "jwk", "jwks", "token", "bearer", "claims", "oauth", "oidc",
    ],
    icon: "key-round",
    contacts: None,
};

const READ: &str = "read";
const CREATE: &str = "create";
const MODES: &[Choice] = &[Choice::new(READ, "Read"), Choice::new(CREATE, "Create")];

const DETECT: &str = "detect";
const TEXT: &str = "text";
const BASE64: &str = "base64";
const BASE64_URL: &str = "base64url";
const KEY_FORMS: &[Choice] = &[
    Choice::new(DETECT, "Detect"),
    Choice::new(TEXT, "Text"),
    Choice::new(BASE64, "Base64"),
    Choice::new(BASE64_URL, "Base64 for URLs"),
];
/// A new token needs one certain secret, so the tool cannot try several forms.
const NEW_KEY_FORMS: &[Choice] = &[
    Choice::new(TEXT, "Text"),
    Choice::new(BASE64, "Base64"),
    Choice::new(BASE64_URL, "Base64 for URLs"),
];

const KEEP: &str = "keep";
const EXPIRES: &[Choice] = &[
    Choice::new(KEEP, "Keep"),
    Choice::new("hour", "In 1 hour"),
    Choice::new("day", "In 1 day"),
    Choice::new("month", "In 30 days"),
];

/// The secret of the example. It protects nothing.
const EXAMPLE_SECRET: &str = "an example secret for the tokens of Kogu";
/// A token for `EXAMPLE_SECRET` that expires on 1 January 2100. Python calculated the
/// signature.
const EXAMPLE_TOKEN: &str = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCIsImtpZCI6ImV4YW1wbGUtMjAyNiJ9.eyJpc3MiOiJodHRwczovL2xvZ2luLmV4YW1wbGUuY29tIiwic3ViIjoidXNlci00ODIxIiwiYXVkIjpbIm9yZGVycyIsImludm9pY2VzIl0sIm5hbWUiOiJIYW5ha28gRXhhbXBsZSIsInNjb3BlIjoicmVhZCB3cml0ZSIsImlhdCI6MTc2NzIyNTYwMCwiZXhwIjo0MTAyNDQ0ODAwfQ.d5iIcZt8_amHV57Y3zj7CmDqV7Q377qmaLQuNaO4JiM";
const EXAMPLE_CLAIMS: &str = r#"{
  "iss": "https://login.example.com",
  "sub": "user-4821",
  "aud": "orders",
  "scope": "read write"
}"#;

/// Reads, checks, and creates JSON Web Tokens.
#[derive(Debug)]
pub struct Jwt;

impl Tool for Jwt {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn modes(&self) -> &'static [Choice] {
        MODES
    }

    fn fields(&self, input: &Input) -> Vec<Field> {
        if input.mode() == CREATE {
            return create_fields(input);
        }
        vec![
            Field::text("source", "Token", Language::Plain)
                .hint("Paste a token, with or without the word Bearer"),
            Field::text("key", "Secret or public key", Language::Pem)
                .hint("Paste a secret, a PEM key, a certificate, or a JSON Web Key")
                .optional(),
            Field::choice("key_form", "Secret as", KEY_FORMS),
        ]
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        control.check()?;
        if input.mode() == CREATE {
            create::create(input, &Clock::system())
        } else {
            read::read(input, &Clock::system())
        }
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Text(text) = clip else {
            return None;
        };
        let description = read::describe(text, &Clock::system())?;
        let input = Input::new(READ).with("source", text);
        Some(Recognition::new(Confidence::Certain, description, input))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        let input = Input::new(mode).with("key", EXAMPLE_SECRET);
        Some(if mode == CREATE {
            input
                .with("source", EXAMPLE_CLAIMS)
                .with_choice("expires", "hour")
        } else {
            input.with("source", EXAMPLE_TOKEN)
        })
    }
}

fn create_fields(input: &Input) -> Vec<Field> {
    let mut fields = vec![
        Field::text("source", "Claims", Language::Json).hint("Type a JSON object"),
        Field::choice("algorithm", "Algorithm", create::ALGORITHMS),
        Field::choice("expires", "Expires", EXPIRES)
            .help("Another value than Keep sets the claims iat and exp."),
        Field::text("key", "Secret or private key", Language::Pem)
            .hint("Paste a secret, a PEM key, or a JSON Web Key"),
        Field::line("key_id", "Key ID")
            .hint("The header names the key with the ID")
            .optional(),
    ];
    // Only the methods with HMAC use a secret text.
    let algorithm = input.choice("algorithm");
    if algorithm.is_empty() || algorithm.starts_with("HS") {
        fields.push(Field::choice("key_form", "Secret as", NEW_KEY_FORMS));
    }
    fields
}
