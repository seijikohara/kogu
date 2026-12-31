//! Tells the start page what a pasted text or a file contains.

use std::{fs::File, io::Read as _, path::Path};

use kogu_tool::{Clip, Confidence, Control, Input, Recognition, format};

use super::{
    READ,
    entry::{self, Entries},
};

/// The part of a long text or of a file that the start page examines, in bytes.
const START: usize = 65_536;
const PRIVATE_START: &str = "-----BEGIN OPENSSH PRIVATE KEY";
/// The types at the start of a line with a public key.
const PUBLIC_STARTS: &[&str] = &["ssh-ed25519 ", "ssh-rsa ", "ssh-dss ", "ecdsa-sha2-", "sk-"];
/// The names of the files that contain several keys.
const FILE_NAMES: &[&str] = &["authorized_keys", "known_hosts"];

/// Returns what a value is, or `None` if the value contains no SSH key.
pub fn recognize(clip: Clip<'_>) -> Option<Recognition> {
    match clip {
        Clip::Text(text) => {
            let (confidence, description) = describe(text)?;
            let input = Input::new(READ).with("source", text);
            Some(Recognition::new(confidence, description, input))
        }
        Clip::Paths([path]) => {
            let description = describe_file(path)?;
            let input = Input::new(READ).with("source", vec![path.clone()]);
            Some(Recognition::new(Confidence::Certain, description, input))
        }
        Clip::Paths(_) | Clip::Picture(_) => None,
    }
}

/// Returns the description of a text that starts with a key.
pub fn describe(text: &str) -> Option<(Confidence, String)> {
    let is_key = |start: &&str| text.starts_with(*start);
    if !text.starts_with(PRIVATE_START) && !PUBLIC_STARTS.iter().any(|start| is_key(start)) {
        return None;
    }
    let found = entry::find(start(text), "", &Control::default());
    let found = match found {
        Ok(found) if found.entries.is_empty() && found.damaged.is_empty() => return None,
        Ok(found) if !found.entries.is_empty() => found,
        _ => return Some((Confidence::Likely, "Damaged SSH key".to_owned())),
    };
    let is_complete = start(text).len() == text.len();
    Some((Confidence::Certain, describe_entries(&found, is_complete)?))
}

fn describe_file(path: &Path) -> Option<String> {
    let mut bytes = Vec::new();
    let file = File::open(path).ok()?;
    file.take(START as u64 + 1).read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let name = path.file_name()?.to_str()?;
    let has_name = name.ends_with(".pub") || FILE_NAMES.contains(&name);
    if !has_name && !text.starts_with(PRIVATE_START) {
        return None;
    }
    let found = entry::find(start(&text), "", &Control::default()).ok()?;
    describe_entries(&found, text.len() <= START)
}

/// Returns the complete lines in the first part of a text.
fn start(text: &str) -> &str {
    if text.len() <= START {
        return text;
    }
    let start = &text[..text.floor_char_boundary(START)];
    start.rfind('\n').map_or(start, |end| &start[..end])
}

fn describe_entries(found: &Entries, is_complete: bool) -> Option<String> {
    let entry = found.entries.first()?;
    if found.entries.len() > 1 {
        let amount = format::count(found.entries.len(), "SSH key");
        return Some(if is_complete {
            amount
        } else {
            format!("More than {amount}")
        });
    }
    let kind = entry.kind();
    let kind = match &entry.private {
        Some(private) if private.encryption.is_some() => format!("Encrypted {kind} private key"),
        Some(_) => format!("{kind} private key"),
        None => format!("{kind} public key"),
    };
    let comment = entry.comment.as_deref().filter(|text| !text.is_empty());
    Some(match comment {
        Some(comment) => format!("{kind}, {comment}"),
        None => kind,
    })
}
