//! Hosts that imitate other hosts with similar letters.

use unicode_script::{Script, UnicodeScript as _};

/// The scripts that belong together in the languages of East Asia.
const GROUPS: [&[Script]; 3] = [
    &[
        Script::Latin,
        Script::Han,
        Script::Hiragana,
        Script::Katakana,
    ],
    &[Script::Latin, Script::Han, Script::Hangul],
    &[Script::Latin, Script::Han, Script::Bopomofo],
];

/// Cyrillic and Greek letters that look like Latin ones in most fonts.
const LOOKALIKES: &str = "асԁеһіјӏорԛѕԝхуοναρ";

/// Returns why the user must check a host, as a complete sentence. `host` has its Unicode
/// form.
pub fn suspicion(host: &str) -> Option<String> {
    for label in host.split('.') {
        let scripts = scripts(label);
        let is_group = GROUPS
            .iter()
            .any(|group| scripts.iter().all(|script| group.contains(script)));
        if scripts.len() > 1 && !is_group {
            let names: Vec<_> = scripts.iter().map(|script| script.full_name()).collect();
            return Some(format!(
                "The host part \"{label}\" mixes letters of several scripts ({}). It can imitate another host.",
                names.join(", ")
            ));
        }
    }
    // A Cyrillic domain at the end shows that the owner uses the script on purpose.
    let (names, end) = host.rsplit_once('.')?;
    if !end.is_ascii() {
        return None;
    }
    let label = names.split('.').find(|label| {
        let is_similar = |c: char| LOOKALIKES.contains(c) || c.is_ascii_digit() || c == '-';
        !label.is_ascii() && label.chars().all(is_similar)
    })?;
    Some(format!(
        "All letters of the host part \"{label}\" look like Latin letters, but they are different. The host can imitate another host."
    ))
}

/// Returns the scripts of the letters. Digits and punctuation belong to all scripts.
fn scripts(label: &str) -> Vec<Script> {
    let mut scripts = Vec::new();
    for character in label.chars() {
        let script = character.script();
        let is_shared = matches!(script, Script::Common | Script::Inherited | Script::Unknown);
        if !is_shared && !scripts.contains(&script) {
            scripts.push(script);
        }
    }
    scripts
}
