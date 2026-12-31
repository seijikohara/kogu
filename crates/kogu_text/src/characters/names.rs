//! The names and the types of characters.

use unicode_properties::{GeneralCategory, UnicodeGeneralCategory as _};

/// The names of the control characters from U+0000. Unicode gives them only as aliases.
const CONTROLS: [&str; 32] = [
    "NULL",
    "START OF HEADING",
    "START OF TEXT",
    "END OF TEXT",
    "END OF TRANSMISSION",
    "ENQUIRY",
    "ACKNOWLEDGE",
    "BELL",
    "BACKSPACE",
    "CHARACTER TABULATION",
    "LINE FEED",
    "LINE TABULATION",
    "FORM FEED",
    "CARRIAGE RETURN",
    "SHIFT OUT",
    "SHIFT IN",
    "DATA LINK ESCAPE",
    "DEVICE CONTROL ONE",
    "DEVICE CONTROL TWO",
    "DEVICE CONTROL THREE",
    "DEVICE CONTROL FOUR",
    "NEGATIVE ACKNOWLEDGE",
    "SYNCHRONOUS IDLE",
    "END OF TRANSMISSION BLOCK",
    "CANCEL",
    "END OF MEDIUM",
    "SUBSTITUTE",
    "ESCAPE",
    "INFORMATION SEPARATOR FOUR",
    "INFORMATION SEPARATOR THREE",
    "INFORMATION SEPARATOR TWO",
    "INFORMATION SEPARATOR ONE",
];

/// Returns the name of a character in the Unicode standard.
pub fn name(character: char) -> String {
    if let Some(name) = CONTROLS.get(character as usize) {
        return (*name).to_owned();
    }
    if character == '\u{7f}' {
        return "DELETE".to_owned();
    }
    match unicode_names2::name(character) {
        Some(name) => name.to_string(),
        None => match character.general_category() {
            GeneralCategory::Control => "CONTROL CHARACTER".to_owned(),
            GeneralCategory::PrivateUse => "PRIVATE USE CHARACTER".to_owned(),
            _ => "CHARACTER WITHOUT A NAME".to_owned(),
        },
    }
}

/// Returns the number of a character, such as `U+3042`.
pub fn code_point(character: char) -> String {
    format!("U+{:04X}", u32::from(character))
}

/// Returns a visible form of a character.
pub fn shape(character: char) -> String {
    match character {
        '\0'..='\u{1f}' => {
            let picture = char::from_u32(0x2400 + u32::from(character));
            picture.unwrap_or(character).to_string()
        }
        '\u{7f}' => "\u{2421}".to_owned(),
        ' ' => "\u{2423}".to_owned(),
        _ => match character.general_category() {
            // A mark needs a character below it.
            GeneralCategory::NonspacingMark | GeneralCategory::EnclosingMark => {
                format!("\u{25cc}{character}")
            }
            GeneralCategory::Control | GeneralCategory::Format => String::new(),
            _ => character.to_string(),
        },
    }
}

/// Returns the type of a character, such as `Lowercase letter`.
pub fn category(character: char) -> &'static str {
    match character.general_category() {
        GeneralCategory::UppercaseLetter => "Uppercase letter",
        GeneralCategory::LowercaseLetter => "Lowercase letter",
        GeneralCategory::TitlecaseLetter => "Title case letter",
        GeneralCategory::ModifierLetter => "Modifier letter",
        GeneralCategory::OtherLetter => "Letter without a case",
        GeneralCategory::NonspacingMark => "Mark without a width",
        GeneralCategory::SpacingMark => "Mark with a width",
        GeneralCategory::EnclosingMark => "Mark around a character",
        GeneralCategory::DecimalNumber => "Digit",
        GeneralCategory::LetterNumber => "Number as a letter",
        GeneralCategory::OtherNumber => "Other number",
        GeneralCategory::ConnectorPunctuation => "Connecting punctuation",
        GeneralCategory::DashPunctuation => "Dash",
        GeneralCategory::OpenPunctuation => "Opening bracket",
        GeneralCategory::ClosePunctuation => "Closing bracket",
        GeneralCategory::InitialPunctuation => "Opening quote",
        GeneralCategory::FinalPunctuation => "Closing quote",
        GeneralCategory::OtherPunctuation => "Punctuation",
        GeneralCategory::MathSymbol => "Mathematical sign",
        GeneralCategory::CurrencySymbol => "Currency sign",
        GeneralCategory::ModifierSymbol => "Modifier sign",
        GeneralCategory::OtherSymbol => "Other sign",
        GeneralCategory::SpaceSeparator => "Space",
        GeneralCategory::LineSeparator => "Line end",
        GeneralCategory::ParagraphSeparator => "Paragraph end",
        GeneralCategory::Control => "Control character",
        GeneralCategory::Format => "Format character",
        GeneralCategory::Surrogate => "Surrogate",
        GeneralCategory::PrivateUse => "Private use",
        GeneralCategory::Unassigned => "Not assigned",
    }
}
