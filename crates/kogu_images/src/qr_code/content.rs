//! The texts that a phone understands as a network, a contact, or a message.

use kogu_tool::{Input, Problem};

/// The longest name of a Wi-Fi network, in bytes. IEEE 802.11 defines the limit.
const NETWORK_LIMIT: usize = 32;
/// The lengths of a password for WPA, in bytes. 64 hexadecimal digits are a key.
const PASSWORD_LENGTHS: std::ops::RangeInclusive<usize> = 8..=64;

/// A text for a code.
pub struct Payload {
    pub text: String,
    /// Whether the text contains a password.
    pub is_secret: bool,
    /// Sentences about values that a phone does not accept.
    pub cautions: Vec<&'static str>,
}

/// Creates the text for the selected content.
///
/// # Errors
///
/// Returns a problem if a value is wrong.
pub fn create(input: &Input) -> Result<Payload, Problem> {
    let public = |text| Payload {
        text,
        is_secret: false,
        cautions: Vec::new(),
    };
    Ok(match input.choice("content") {
        "wifi" => {
            let security = input.choice("security");
            let password = if security == "nopass" {
                ""
            } else {
                input.text("password")
            };
            wifi(
                input.text("network"),
                password,
                security,
                input.is_on("is_hidden"),
            )
        }
        "contact" => public(contact(input)?),
        "email" => public(email(
            input.text("email").trim(),
            input.text("subject"),
            input.text("message"),
        )),
        "phone" => public(phone(input.text("phone"))?),
        _ => public(input.text("source").to_owned()),
    })
}

/// Creates the text of a Wi-Fi network in the form of the reader ZXing. Android and iOS use
/// the same form.
/// <https://github.com/zxing/zxing/wiki/Barcode-Contents#wi-fi-network-config-android-ios-11>
fn wifi(network: &str, password: &str, security: &str, is_hidden: bool) -> Payload {
    let mut text = format!("WIFI:T:{security};S:{};", escape_wifi(network));
    if !password.is_empty() {
        text.push_str(&format!("P:{};", escape_wifi(password)));
    }
    if is_hidden {
        text.push_str("H:true;");
    }
    text.push(';');
    let mut cautions = Vec::new();
    if network.len() > NETWORK_LIMIT {
        cautions.push("The name of a Wi-Fi network has 32 bytes or fewer.");
    }
    if security == "WPA" && !PASSWORD_LENGTHS.contains(&password.len()) {
        cautions.push("A WPA password has 8 to 63 characters.");
    }
    Payload {
        text,
        is_secret: !password.is_empty(),
        cautions,
    }
}

/// Adds a backslash to each character with a meaning.
fn escape_wifi(text: &str) -> String {
    escape(text, &['\\', ';', ',', ':', '"'])
}

fn escape(text: &str, special: &[char]) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        if special.contains(&character) {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

/// Creates a vCard 3.0 (RFC 2426). All phones read the version.
fn contact(input: &Input) -> Result<String, Problem> {
    let value = |id| escape_card(input.text(id).trim());
    let (first, last) = (value("first_name"), value("last_name"));
    let organization = value("organization");
    let full = format!("{first} {last}");
    let full = match full.trim() {
        "" => organization.as_str(),
        full => full,
    };
    if full.is_empty() {
        return Err(Problem::new("The contact has no name.")
            .hint("Enter a first name, a last name, or an organization.")
            .in_field("first_name"));
    }
    let mut lines = vec![
        "BEGIN:VCARD".to_owned(),
        "VERSION:3.0".to_owned(),
        format!("N:{last};{first};;;"),
        format!("FN:{full}"),
    ];
    for (name, value) in [
        ("ORG", organization.clone()),
        ("TEL", value("phone")),
        ("EMAIL", value("email")),
        // The value is a URI, which has no escapes.
        ("URL", input.text("website").trim().to_owned()),
    ] {
        if !value.is_empty() {
            lines.push(format!("{name}:{value}"));
        }
    }
    lines.push("END:VCARD".to_owned());
    Ok(lines.join("\r\n"))
}

fn escape_card(text: &str) -> String {
    let lines: Vec<_> = text
        .lines()
        .map(|line| escape(line, &['\\', ';', ',']))
        .collect();
    lines.join("\\n")
}

/// Creates a link for an e-mail (RFC 6068).
fn email(address: &str, subject: &str, message: &str) -> String {
    let mut link = format!("mailto:{}", encode(address, "@"));
    let mut separator = '?';
    for (name, value) in [("subject", subject), ("body", message)] {
        if !value.is_empty() {
            // The standard requires CR LF between two lines.
            let value = value.lines().collect::<Vec<_>>().join("\r\n");
            link.push_str(&format!("{separator}{name}={}", encode(&value, "")));
            separator = '&';
        }
    }
    link
}

/// Creates a link for a call (RFC 3966).
fn phone(number: &str) -> Result<String, Problem> {
    let mut link = "tel:".to_owned();
    for (position, character) in number.char_indices() {
        match character {
            '0'..='9' | '+' | '*' => link.push(character),
            '#' => link.push_str("%23"),
            ' ' | '-' | '.' | '(' | ')' | '/' => {}
            _ => {
                let message =
                    format!("A phone number does not contain \u{201c}{character}\u{201d}.");
                return Err(Problem::new(message)
                    .hint("Enter digits, such as +1 555 0100.")
                    .in_field("phone")
                    .at(position..position + character.len_utf8()));
            }
        }
    }
    if !number.contains(|character: char| character.is_ascii_digit()) {
        return Err(Problem::new("The phone number has no digit.")
            .hint("Enter digits, such as +1 555 0100.")
            .in_field("phone"));
    }
    Ok(link)
}

/// Encodes all bytes except letters, digits, `-._~`, and the characters in `allowed`.
fn encode(text: &str, allowed: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        let character = char::from(byte);
        if byte.is_ascii_alphanumeric() || "-._~".contains(character) || allowed.contains(character)
        {
            encoded.push(character);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_network_escapes_its_special_characters() {
        // The example is from the documentation of ZXing.
        let payload = wifi("mynetwork", "mypass", "WPA", false);
        assert_eq!(payload.text, "WIFI:T:WPA;S:mynetwork;P:mypass;;");
        assert!(payload.is_secret);
        assert_eq!(payload.cautions, ["A WPA password has 8 to 63 characters."]);
        let payload = wifi(r#""foo;bar\baz""#, "a:b,c;d\\e", "WPA", true);
        assert_eq!(
            payload.text,
            r#"WIFI:T:WPA;S:\"foo\;bar\\baz\";P:a\:b\,c\;d\\e;H:true;;"#
        );
        assert!(payload.cautions.is_empty());
        let payload = wifi("カフェ", "", "nopass", false);
        assert_eq!(payload.text, "WIFI:T:nopass;S:カフェ;;");
        assert!(!payload.is_secret);
        assert_eq!(wifi(&"n".repeat(33), "", "nopass", false).cautions.len(), 1);
    }

    #[test]
    fn a_contact_is_a_card() {
        let input = Input::new("create")
            .with("first_name", "Aiko")
            .with("last_name", "Mori; Jr.")
            .with("organization", "Example, Inc.")
            .with("phone", "+81 3 0000 0000")
            .with("website", "https://example.com/a,b");
        assert_eq!(
            contact(&input).unwrap(),
            "BEGIN:VCARD\r\nVERSION:3.0\r\nN:Mori\\; Jr.;Aiko;;;\r\nFN:Aiko Mori\\; Jr.\r\n\
             ORG:Example\\, Inc.\r\nTEL:+81 3 0000 0000\r\nURL:https://example.com/a,b\r\n\
             END:VCARD"
        );
        let company = Input::new("create").with("organization", "Example");
        assert!(contact(&company).unwrap().contains("FN:Example\r\n"));
        let problem = contact(&Input::new("create")).unwrap_err();
        assert_eq!(problem.message, "The contact has no name.");
    }

    #[test]
    fn an_email_is_a_link() {
        assert_eq!(email("a@example.com", "", ""), "mailto:a@example.com");
        // Python: urllib.parse.quote("Größe & 1\r\nzwei", safe="")
        assert_eq!(
            email("a+b@example.com", "Hi there", "Größe & 1\nzwei"),
            "mailto:a%2Bb@example.com?subject=Hi%20there&body=Gr%C3%B6%C3%9Fe%20%26%201%0D%0Azwei"
        );
        assert_eq!(
            email("a@example.com", "", "b"),
            "mailto:a@example.com?body=b"
        );
    }

    #[test]
    fn a_phone_number_has_only_digits_and_signs() {
        assert_eq!(phone("+1 (555) 010-0").unwrap(), "tel:+15550100");
        assert_eq!(phone("*#06#").unwrap(), "tel:*%2306%23");
        let problem = phone("+1 x5").unwrap_err();
        assert_eq!(problem.message, "A phone number does not contain “x”.");
        assert_eq!(problem.place, Some(3..4));
        for number in ["+", "#", " "] {
            let problem = phone(number).unwrap_err();
            assert_eq!(
                problem.message, "The phone number has no digit.",
                "{number}"
            );
        }
    }
}
