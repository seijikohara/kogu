//! What the text of a code means.

use kogu_tool::Fact;

/// The meaning of a text.
pub struct Meaning {
    /// The type for the user, such as `Wi-Fi network`.
    pub kind: &'static str,
    /// The values in the text.
    pub facts: Vec<Fact>,
    /// Whether the text contains a password or a key.
    pub is_secret: bool,
}

impl Meaning {
    fn new(kind: &'static str, facts: Vec<Fact>) -> Self {
        Self {
            kind,
            facts,
            is_secret: false,
        }
    }

    /// Finds the type of a text.
    pub fn of(text: &str) -> Self {
        let text = text.trim();
        if let Some(rest) = after(text, "WIFI:") {
            return network(rest);
        }
        if let Some(rest) = after(text, "MECARD:") {
            let facts = parameters(rest).into_iter().filter_map(|(name, value)| {
                // The format has only one form of the name.
                let name = if name == "N" { "FN" } else { &name };
                Some(Fact::new(card_name(name)?, value))
            });
            return Self::new("Contact", facts.collect());
        }
        if after(text, "BEGIN:VCARD").is_some() {
            return Self::new("Contact", card(text));
        }
        if after(text, "BEGIN:VEVENT")
            .or(after(text, "BEGIN:VCALENDAR"))
            .is_some()
        {
            return Self::new("Calendar event", Vec::new());
        }
        if let Some(rest) = after(text, "mailto:") {
            return Self::new("E-mail", email(rest));
        }
        if let Some(rest) = after(text, "MATMSG:") {
            let facts = parameters(rest).into_iter().filter_map(|(name, value)| {
                let name = match name.as_str() {
                    "TO" => "To",
                    "SUB" => "Subject",
                    "BODY" => "Message",
                    _ => return None,
                };
                Some(Fact::new(name, value))
            });
            return Self::new("E-mail", facts.collect());
        }
        if let Some(rest) = after(text, "tel:") {
            return Self::new("Phone number", vec![Fact::new("Number", decode(rest))]);
        }
        if let Some(rest) = after(text, "SMSTO:").or(after(text, "sms:")) {
            let number = rest.split([':', '?']).next().unwrap_or(rest);
            return Self::new("Text message", vec![Fact::new("Number", number)]);
        }
        if let Some(rest) = after(text, "geo:") {
            let place = rest.split(['?', ';']).next().unwrap_or(rest);
            return Self::new("Place", vec![Fact::new("Coordinates", place)]);
        }
        if after(text, "otpauth:").is_some() {
            // The link contains the key for all future passwords.
            return Self {
                is_secret: true,
                ..Self::new("Key for one-time passwords", Vec::new())
            };
        }
        if let Some(rest) = after(text, "https://").or(after(text, "http://")) {
            return Self::new("URL", link(rest));
        }
        Self::new("Text", Vec::new())
    }
}

/// Returns the text after a prefix. The case of the prefix has no meaning.
fn after<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let (start, rest) = text.split_at_checked(prefix.len())?;
    start.eq_ignore_ascii_case(prefix).then_some(rest)
}

fn link(rest: &str) -> Vec<Fact> {
    let authority = rest.split(['/', '?', '#', '\\']).next().unwrap_or(rest);
    // A name before the host can imitate another host.
    let (user, host) = match authority.rsplit_once('@') {
        Some((user, host)) => (Some(user), host),
        None => (None, authority),
    };
    let mut facts = vec![Fact::new("Host", host)];
    if user.is_some() {
        facts.push(
            Fact::new("User name", "Before the host")
                .tone(kogu_tool::Tone::Caution)
                .note("The text before the sign @ is not the host."),
        );
    }
    facts
}

fn network(rest: &str) -> Meaning {
    let mut facts = Vec::new();
    let mut is_secret = false;
    for (name, value) in parameters(rest) {
        facts.push(match name.to_ascii_uppercase().as_str() {
            "S" => Fact::new("Network name", value),
            "T" => {
                let is_open = value.is_empty() || value.eq_ignore_ascii_case("nopass");
                Fact::new("Security", if is_open { "None".to_owned() } else { value })
            }
            "P" if !value.is_empty() => {
                is_secret = true;
                Fact::new("Password", value).secret()
            }
            "H" if value.eq_ignore_ascii_case("true") => Fact::new("Hidden network", "Yes"),
            _ => continue,
        });
    }
    Meaning {
        is_secret,
        ..Meaning::new("Wi-Fi network", facts)
    }
}

/// Splits `S:name;P:a\;b;;` into names and values without the backslashes.
fn parameters(text: &str) -> Vec<(String, String)> {
    let mut parameters = Vec::new();
    let mut name = None;
    let mut part = String::new();
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        match character {
            '\\' => part.extend(characters.next()),
            ':' if name.is_none() => name = Some(std::mem::take(&mut part)),
            ';' => {
                let value = std::mem::take(&mut part);
                if let Some(name) = name.take() {
                    parameters.push((name, value));
                }
            }
            _ => part.push(character),
        }
    }
    if let Some(name) = name {
        parameters.push((name, part));
    }
    parameters
}

fn card_name(name: &str) -> Option<&'static str> {
    Some(match name.to_ascii_uppercase().as_str() {
        "FN" => "Name",
        "ORG" => "Organization",
        "TITLE" => "Title",
        "TEL" => "Phone",
        "EMAIL" => "E-mail",
        "URL" => "Website",
        _ => return None,
    })
}

/// Returns the usual values of a vCard.
fn card(text: &str) -> Vec<Fact> {
    // A line that starts with a space continues the line before it.
    let text = text
        .replace("\r\n", "\n")
        .replace("\n ", "")
        .replace("\n\t", "");
    let facts = text.lines().filter_map(|line| {
        let (start, value) = line.split_once(':')?;
        // Parameters follow the name, such as `TEL;TYPE=CELL`. A group can be before it.
        let name = start.split(';').next().unwrap_or(start);
        let name = name.rsplit('.').next().unwrap_or(name);
        let mut plain = String::new();
        let mut characters = value.chars();
        while let Some(character) = characters.next() {
            match character {
                '\\' => match characters.next() {
                    Some('n' | 'N') => plain.push('\n'),
                    other => plain.extend(other),
                },
                _ => plain.push(character),
            }
        }
        Some(Fact::new(card_name(name)?, plain.trim()))
    });
    facts.filter(|fact| !fact.value.is_empty()).collect()
}

fn email(rest: &str) -> Vec<Fact> {
    let (address, query) = rest.split_once('?').unwrap_or((rest, ""));
    let mut facts = vec![Fact::new("To", decode(address))];
    for part in query.split('&') {
        let (name, value) = part.split_once('=').unwrap_or((part, ""));
        let name = match name.to_ascii_lowercase().as_str() {
            "subject" => "Subject",
            "body" => "Message",
            _ => continue,
        };
        facts.push(Fact::new(name, decode(value)));
    }
    facts
}

/// Decodes `%20` and similar parts. A wrong part stays.
fn decode(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let [first, after @ ..] = rest {
        rest = after;
        let digits = after.get(..2).filter(|_| *first == b'%');
        let digits = digits.and_then(|digits| std::str::from_utf8(digits).ok());
        let is_hex = |digits: &&str| digits.bytes().all(|digit| digit.is_ascii_hexdigit());
        match digits
            .filter(is_hex)
            .map(|digits| u8::from_str_radix(digits, 16))
        {
            Some(Ok(byte)) => {
                bytes.push(byte);
                rest = &after[2..];
            }
            _ => bytes.push(*first),
        }
    }
    String::from_utf8(bytes).unwrap_or_else(|_| text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(text: &str) -> (&'static str, Vec<(String, String)>) {
        let meaning = Meaning::of(text);
        let facts = meaning.facts.into_iter();
        (
            meaning.kind,
            facts.map(|fact| (fact.name, fact.value)).collect(),
        )
    }

    fn check(text: &str, kind: &str, expected: &[(&str, &str)]) {
        let (found, facts) = values(text);
        assert_eq!(found, kind, "{text}");
        let facts: Vec<_> = facts
            .iter()
            .map(|(name, value)| (&**name, &**value))
            .collect();
        assert_eq!(facts, expected, "{text}");
    }

    #[test]
    fn a_network_has_a_secret_password() {
        // The text is from the documentation of ZXing, with more values.
        let text = r#"WIFI:T:WPA;S:\"foo\;bar\\baz\";P:a\:b;H:true;;"#;
        let expected = [
            ("Security", "WPA"),
            ("Network name", r#""foo;bar\baz""#),
            ("Password", "a:b"),
            ("Hidden network", "Yes"),
        ];
        check(text, "Wi-Fi network", &expected);
        let meaning = Meaning::of(text);
        assert!(meaning.is_secret);
        let password = meaning.facts.iter().find(|fact| fact.name == "Password");
        assert!(password.unwrap().is_secret);
        assert!(!Meaning::of("WIFI:T:nopass;S:a;;").is_secret);
        check("wifi:S:open", "Wi-Fi network", &[("Network name", "open")]);
    }

    #[test]
    fn a_link_shows_its_real_host() {
        check("https://example.com/a?b", "URL", &[("Host", "example.com")]);
        check("HTTP://EXAMPLE.COM", "URL", &[("Host", "EXAMPLE.COM")]);
        let imitation = Meaning::of("https://bank.example@192.0.2.1/login");
        assert_eq!(imitation.facts[0].value, "192.0.2.1");
        assert_eq!(imitation.facts.len(), 2);
    }

    #[test]
    fn finds_the_other_types() {
        let card = "BEGIN:VCARD\r\nVERSION:3.0\r\nN:Mori;Aiko;;;\r\nFN:Aiko \r\n Mori\r\n\
                    item1.TEL;TYPE=CELL:+81 3\r\nORG:Example\\, Inc.\r\nEND:VCARD";
        let expected = [
            ("Name", "Aiko Mori"),
            ("Phone", "+81 3"),
            ("Organization", "Example, Inc."),
        ];
        check(card, "Contact", &expected);
        let expected = [("Name", "Mori,Aiko"), ("Phone", "03")];
        check("MECARD:N:Mori,Aiko;TEL:03;;", "Contact", &expected);
        let expected = [
            ("To", "a@example.com"),
            ("Subject", "Hi there"),
            ("Message", "é"),
        ];
        check(
            "mailto:a@example.com?subject=Hi%20there&body=%C3%A9",
            "E-mail",
            &expected,
        );
        check("tel:*%2306%23", "Phone number", &[("Number", "*#06#")]);
        check("SMSTO:123:hello", "Text message", &[("Number", "123")]);
        check(
            "geo:35.5,139.25?q=a",
            "Place",
            &[("Coordinates", "35.5,139.25")],
        );
        assert!(Meaning::of("otpauth://totp/a?secret=ABC").is_secret);
        for text in ["", "Kogu", "値:値", "tel", "https:/example.com"] {
            check(text, "Text", &[]);
        }
    }

    #[test]
    fn a_wrong_escape_stays() {
        assert_eq!(decode("100%"), "100%");
        assert_eq!(decode("%zz%+1%4"), "%zz%+1%4");
        assert_eq!(decode("%FF"), "%FF");
        assert_eq!(decode("%E5%80%A4"), "値");
        assert_eq!(parameters("a\\"), []);
    }
}
