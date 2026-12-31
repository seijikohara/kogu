//! Tells the start page what a pasted text or a file contains.

use std::path::Path;

use kogu_tool::{Clip, Confidence, Control, Input, Recognition, Start};
use pgp::composed::PublicOrSecret;

use super::{READ, read};

/// The part of a text or of a file that the start page examines, in bytes.
const START: usize = 65_536;
const PUBLIC_START: &str = "-----BEGIN PGP PUBLIC KEY BLOCK";
const PRIVATE_START: &str = "-----BEGIN PGP PRIVATE KEY BLOCK";
/// The usual extensions of a binary file with keys.
const EXTENSIONS: &[&str] = &["gpg", "pgp", "key"];
/// The extensions that only the programs for OpenPGP use.
const CLEAR_EXTENSIONS: &[&str] = &["gpg", "pgp"];

/// Returns what a value is, or `None` if the value contains no OpenPGP key.
pub fn recognize(clip: Clip<'_>) -> Option<Recognition> {
    let (confidence, description, input) = match clip {
        Clip::Text(text) => {
            let input = Input::new(READ).with("source", text);
            (Confidence::Certain, describe(text)?, input)
        }
        Clip::Paths([path]) => {
            let input = Input::new(READ).with("source", vec![path.clone()]);
            let start = Start::read(path, START as u64 + 1)?;
            let (confidence, description) = describe_file(path, start)?;
            (confidence, description, input)
        }
        Clip::Paths(_) | Clip::Picture(_) => return None,
    };
    Some(Recognition::new(confidence, description, input))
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

/// Returns the description of a file with a key. Only the name can show the type if the
/// content is not on this Mac. A file with an OpenPGP extension can also contain an
/// encrypted message, and other programs use the extension `key` too.
pub(super) fn describe_file(path: &Path, start: Start) -> Option<(Confidence, String)> {
    let extension = path.extension().and_then(|extension| extension.to_str());
    let extension = extension.map(str::to_ascii_lowercase);
    let has_extension = |extensions: &[&str]| {
        let extension = extension.as_deref();
        extension.is_some_and(|extension| extensions.contains(&extension))
    };
    let Some(bytes) = start.content() else {
        let has_name = has_extension(CLEAR_EXTENSIONS);
        return has_name.then(|| (Confidence::Possible, "OpenPGP file".to_owned()));
    };
    let description = describe(&String::from_utf8_lossy(&bytes)).or_else(|| {
        let is_binary = has_extension(EXTENSIONS) && bytes.len() <= START;
        is_binary.then(|| describe_keys(&bytes)).flatten()
    });
    Some((Confidence::Certain, description?))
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
