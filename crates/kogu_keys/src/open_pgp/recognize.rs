//! Tells the start page what a pasted text or a file contains.

use std::{fs::File, io::Read as _, path::Path};

use kogu_tool::{Clip, Confidence, Control, Input, Recognition};
use pgp::composed::PublicOrSecret;

use super::{READ, read};

/// The part of a text or of a file that the start page examines, in bytes.
const START: usize = 65_536;
const PUBLIC_START: &str = "-----BEGIN PGP PUBLIC KEY BLOCK";
const PRIVATE_START: &str = "-----BEGIN PGP PRIVATE KEY BLOCK";
/// The usual extensions of a binary file with keys.
const EXTENSIONS: &[&str] = &["gpg", "pgp", "key"];

/// Returns what a value is, or `None` if the value contains no OpenPGP key.
pub fn recognize(clip: Clip<'_>) -> Option<Recognition> {
    let (description, input) = match clip {
        Clip::Text(text) => {
            let input = Input::new(READ).with("source", text);
            (describe(text)?, input)
        }
        Clip::Paths([path]) => {
            let input = Input::new(READ).with("source", vec![path.clone()]);
            (describe_file(path)?, input)
        }
        Clip::Paths(_) | Clip::Picture(_) => return None,
    };
    Some(Recognition::new(Confidence::Certain, description, input))
}

/// Returns the description of a text that starts with a key.
pub fn describe(text: &str) -> Option<String> {
    let text = text.trim_start_matches('\u{feff}').trim_start();
    let kind = if text.starts_with(PUBLIC_START) {
        "OpenPGP public key"
    } else if text.starts_with(PRIVATE_START) {
        "OpenPGP private key"
    } else {
        return None;
    };
    if text.len() > START {
        // The rest of the first key can be outside the examined part.
        return Some(kind.to_owned());
    }
    let description = describe_keys(text.as_bytes());
    Some(description.unwrap_or_else(|| "Damaged OpenPGP key".to_owned()))
}

fn describe_file(path: &Path) -> Option<String> {
    let mut bytes = Vec::new();
    let file = File::open(path).ok()?;
    file.take(START as u64 + 1).read_to_end(&mut bytes).ok()?;
    if let Some(description) = describe(&String::from_utf8_lossy(&bytes)) {
        return Some(description);
    }
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    if !EXTENSIONS.contains(&extension.as_str()) || bytes.len() > START {
        return None;
    }
    describe_keys(&bytes)
}

fn describe_keys(bytes: &[u8]) -> Option<String> {
    let found = read::find(bytes, &Control::default()).ok()?;
    if found.keys.len() > 1 {
        return Some(format!("{} OpenPGP keys", found.keys.len()));
    }
    let (kind, details) = match found.keys.first()? {
        PublicOrSecret::Public(key) => ("OpenPGP public key", &key.details),
        PublicOrSecret::Secret(key) => ("OpenPGP private key", &key.details),
    };
    let user = details.users.first().and_then(|user| user.id.as_str());
    Some(match user {
        Some(user) => format!("{kind}, {user}"),
        None => kind.to_owned(),
    })
}
