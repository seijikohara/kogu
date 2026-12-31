//! Measures the strength of a password.

use kogu_tool::{Fact, Meter, Report, Tone};
use zxcvbn::{
    Score,
    feedback::{Suggestion, Warning},
    time_estimates::CrackTimeSeconds,
};

/// The number of characters that the check uses. The time of the library grows faster than
/// the length, and a password with many symbols needs the most time.
const CHARACTERS_USED: usize = 64;

/// Describes the strength of a password. The result does not contain the password.
pub fn check(password: &str) -> Report {
    let rest = password.char_indices().nth(CHARACTERS_USED);
    let start = rest.map_or(password, |(end, _)| &password[..end]);
    let result = zxcvbn::zxcvbn(start, &[]);
    let (rating, share, tone) = match result.score() {
        Score::Zero => ("very weak", 0.2, Tone::Bad),
        Score::One => ("weak", 0.4, Tone::Bad),
        Score::Two => ("fair", 0.6, Tone::Caution),
        Score::Three => ("good", 0.8, Tone::Good),
        _ => ("strong", 1.0, Tone::Good),
    };
    let mut report = Report::new()
        .note(tone, format!("The password is {rating}."))
        .with(Meter {
            title: "Strength".to_owned(),
            share,
            value: capitalized(rating),
            tone,
        });
    if let Some(feedback) = result.feedback() {
        if let Some(warning) = feedback.warning() {
            report = report.note(Tone::Caution, reason(warning));
        }
        for suggestion in feedback.suggestions() {
            report = report.note(Tone::Plain, advice(*suggestion));
        }
    }
    let times = result.crack_times();
    let fact = |name, time: CrackTimeSeconds, note| {
        Fact::new(name, capitalized(&time.to_string())).note(note)
    };
    report = report.facts(
        "Time to guess the password",
        vec![
            fact(
                "Website with a limit",
                times.online_throttling_100_per_hour(),
                "100 attempts per hour",
            ),
            fact(
                "Website without a limit",
                times.online_no_throttling_10_per_second(),
                "10 attempts per second",
            ),
            fact(
                "Stolen hash, slow method",
                times.offline_slow_hashing_1e4_per_second(),
                "10,000 attempts per second, for example with bcrypt",
            ),
            fact(
                "Stolen hash, fast method",
                times.offline_fast_hashing_1e10_per_second(),
                "10 billion attempts per second, for example with SHA-256",
            ),
        ],
    );
    if rest.is_some() {
        let text = format!("The result applies to the first {CHARACTERS_USED} characters.");
        report = report.note(Tone::Plain, text);
    }
    report.note(
        Tone::Plain,
        "Kogu checks the password on your Mac, and does not send it to a server.",
    )
}

fn capitalized(text: &str) -> String {
    let mut text = text.to_owned();
    if let Some(first) = text.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    text
}

const fn reason(warning: Warning) -> &'static str {
    match warning {
        Warning::StraightRowsOfKeysAreEasyToGuess => {
            "The password contains keys that are next to each other in a row."
        }
        Warning::ShortKeyboardPatternsAreEasyToGuess => {
            "The password contains a short pattern of keys that are next to each other."
        }
        Warning::RepeatsLikeAaaAreEasyToGuess => {
            "The password repeats one character, such as \"aaa\"."
        }
        Warning::RepeatsLikeAbcAbcAreOnlySlightlyHarderToGuess => {
            "The password repeats a part, such as \"abcabc\"."
        }
        Warning::ThisIsATop10Password => "The password is one of the 10 most common passwords.",
        Warning::ThisIsATop100Password => "The password is one of the 100 most common passwords.",
        Warning::ThisIsACommonPassword => "The password is in lists of common passwords.",
        Warning::ThisIsSimilarToACommonlyUsedPassword => {
            "The password is similar to a common password."
        }
        Warning::SequencesLikeAbcAreEasyToGuess => {
            "The password contains a sequence, such as \"abc\" or \"6543\"."
        }
        Warning::RecentYearsAreEasyToGuess => "The password contains a recent year.",
        Warning::AWordByItselfIsEasyToGuess => "The password is only one word.",
        Warning::DatesAreOftenEasyToGuess => "The password contains a date.",
        Warning::NamesAndSurnamesByThemselvesAreEasyToGuess => "The password is only a name.",
        Warning::CommonNamesAndSurnamesAreEasyToGuess => "The password contains a common name.",
    }
}

const fn advice(suggestion: Suggestion) -> &'static str {
    match suggestion {
        Suggestion::UseAFewWordsAvoidCommonPhrases => {
            "Use several words that do not form a common phrase."
        }
        Suggestion::NoNeedForSymbolsDigitsOrUppercaseLetters => {
            "A long password needs no symbols, digits, or uppercase letters."
        }
        Suggestion::AddAnotherWordOrTwo => "Add one or two words. Rare words are better.",
        Suggestion::CapitalizationDoesntHelpVeryMuch => {
            "Add other characters. An uppercase first letter adds little strength."
        }
        Suggestion::AllUppercaseIsAlmostAsEasyToGuessAsAllLowercase => {
            "Add other characters. Uppercase letters alone add little strength."
        }
        Suggestion::ReversedWordsArentMuchHarderToGuess => {
            "Use another word. A reversed word adds little strength."
        }
        Suggestion::PredictableSubstitutionsDontHelpVeryMuch => {
            "Use another word. A usual replacement, such as @ for a, adds little strength."
        }
        Suggestion::UseALongerKeyboardPatternWithMoreTurns => {
            "Use a longer pattern of keys that changes its direction more often."
        }
        Suggestion::AvoidRepeatedWordsAndCharacters => "Avoid repeated words and characters.",
        Suggestion::AvoidSequences => "Avoid sequences of letters and digits.",
        Suggestion::AvoidRecentYears => "Avoid recent years.",
        Suggestion::AvoidYearsThatAreAssociatedWithYou => {
            "Avoid years that other people connect with you."
        }
        Suggestion::AvoidDatesAndYearsThatAreAssociatedWithYou => {
            "Avoid dates and years that other people connect with you."
        }
    }
}
