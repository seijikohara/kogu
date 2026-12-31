//! The tool that creates text for a draft layout.

mod texts;

use fastrand::Rng;
use kogu_tool::{
    Choice, Control, Fact, Field, Group, Info, Input, Language, Problem, Report, Tool, Trigger,
    format,
};

use crate::outcome;

static INFO: Info = Info {
    id: "placeholder-text",
    name: "Placeholder Text",
    summary: "Create text for a draft layout",
    group: Group::Text,
    keywords: &["lorem ipsum", "dummy", "filler", "sample", "draft"],
    icon: "text-quote",
    contacts: None,
};

const LATIN: &str = "latin";
const ENGLISH: &str = "english";
const JAPANESE: &str = "japanese";
const LANGUAGES: &[Choice] = &[
    Choice::new(LATIN, "Latin"),
    Choice::new(ENGLISH, "English"),
    Choice::new(JAPANESE, "Japanese"),
];

const PARAGRAPHS: &str = "paragraphs";
const SENTENCES: &str = "sentences";
const WORDS: &str = "words";
const UNITS: &[Choice] = &[
    Choice::new(PARAGRAPHS, "Paragraphs"),
    Choice::new(SENTENCES, "Sentences"),
    Choice::new(WORDS, "Words"),
];

const DEFAULT_AMOUNT: i64 = 3;
const LARGEST_AMOUNT: i64 = 200;

/// The smallest and the largest number of sentences in a paragraph.
const PARAGRAPH_SENTENCES: std::ops::RangeInclusive<usize> = 3..=6;
/// The smallest and the largest number of words in a random sentence.
const SENTENCE_WORDS: std::ops::RangeInclusive<usize> = 6..=14;
/// A random sentence with more words has a comma.
const WORDS_WITHOUT_COMMA: usize = 9;
/// The number of words before and after a comma.
const WORDS_AT_COMMA: usize = 3;

/// Creates text for a draft layout.
#[derive(Debug)]
pub struct PlaceholderText;

impl Tool for PlaceholderText {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn fields(&self, _: &Input) -> Vec<Field> {
        vec![
            Field::choice("language", "Language", LANGUAGES),
            Field::choice("unit", "Unit", UNITS),
            Field::number("amount", "Amount", DEFAULT_AMOUNT, 1, LARGEST_AMOUNT),
            Field::switch("starts_at_beginning", "Start with the first sentence", true)
                .help("The text starts with “Lorem ipsum” or with the first sentence of the book."),
        ]
    }

    fn trigger(&self, _: &Input) -> Trigger {
        Trigger::Again { label: "Generate" }
    }

    fn run(&self, input: &Input, _: &Control) -> Result<Report, Problem> {
        let amount = input.number("amount").clamp(1, LARGEST_AMOUNT);
        let amount = usize::try_from(amount).unwrap_or(1);
        let mut sentences = Sentences::new(
            input.choice("language"),
            input.is_on("starts_at_beginning"),
            Rng::new(),
        );
        let draft = sentences.draft(input.choice("unit"), amount);
        let facts = vec![
            Fact::new("Words", format::number(draft.words as u64)),
            Fact::new(
                "Characters",
                format::number(draft.text.trim_end().chars().count() as u64),
            ),
            Fact::new("Source", sentences.source()),
        ];
        let mut report = Report::new();
        let title = "Placeholder text";
        outcome::push_text(
            &mut report,
            title,
            draft.text,
            Language::Plain,
            "placeholder",
        );
        Ok(report.facts("Information", facts))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        Some(Input::new(mode))
    }
}

/// A text for a layout.
#[derive(Debug)]
struct Draft {
    text: String,
    words: usize,
}

/// Supplies sentences without an end.
struct Sentences {
    language: &'static str,
    /// The position of the next sentence in the text of the language.
    next: usize,
    random: Rng,
}

impl Sentences {
    fn new(language: &'static str, starts_at_beginning: bool, mut random: Rng) -> Self {
        let next = match (starts_at_beginning, language) {
            (true, _) => 0,
            // All later sentences are random.
            (false, LATIN) => texts::LATIN.len(),
            (false, _) => random.usize(1..book(language).len()),
        };
        Self {
            language,
            next,
            random,
        }
    }

    /// Returns the words of the next sentence. A book starts again after its last sentence.
    fn next(&mut self) -> Vec<String> {
        let sentences = book(self.language);
        let position = self.next;
        self.next += 1;
        if self.language == LATIN && position >= sentences.len() {
            return self.random_sentence();
        }
        let sentence = sentences.get(position % sentences.len());
        let sentence = sentence.copied().unwrap_or_default();
        let separator = if self.language == JAPANESE { '|' } else { ' ' };
        sentence.split(separator).map(str::to_owned).collect()
    }

    fn random_sentence(&mut self) -> Vec<String> {
        let length = self.random.usize(SENTENCE_WORDS);
        let mut words = self.random.choose_multiple(texts::LATIN_WORDS, length);
        self.random.shuffle(&mut words);
        let mut words: Vec<String> = words.into_iter().map(|word| (*word).to_owned()).collect();
        if let Some(first) = words.first_mut() {
            let mut letters = first.chars();
            let capital = letters.next().map(|letter| letter.to_ascii_uppercase());
            *first = capital.into_iter().chain(letters).collect();
        }
        if length > WORDS_WITHOUT_COMMA {
            let comma = self
                .random
                .usize(WORDS_AT_COMMA - 1..length - WORDS_AT_COMMA);
            if let Some(word) = words.get_mut(comma) {
                word.push(',');
            }
        }
        if let Some(last) = words.last_mut() {
            last.push('.');
        }
        words
    }

    /// Returns a text with a number of paragraphs, sentences, or words.
    fn draft(&mut self, unit: &str, amount: usize) -> Draft {
        let mut paragraphs: Vec<Vec<String>> = Vec::new();
        match unit {
            WORDS => {
                let mut words = Vec::new();
                while words.len() < amount {
                    words.extend(self.next());
                }
                words.truncate(amount);
                if let Some(last) = words.last_mut() {
                    // The text ends inside a sentence.
                    let length = last.trim_end_matches([',', ';', ':', '、']).len();
                    last.truncate(length);
                }
                paragraphs.push(words);
            }
            SENTENCES => paragraphs.push((0..amount).flat_map(|_| self.next()).collect()),
            _ => {
                for _ in 0..amount {
                    let length = self.random.usize(PARAGRAPH_SENTENCES);
                    paragraphs.push((0..length).flat_map(|_| self.next()).collect());
                }
            }
        }
        let words = paragraphs.iter().map(Vec::len).sum();
        let separator = if self.language == JAPANESE { "" } else { " " };
        let paragraphs: Vec<_> = paragraphs
            .iter()
            .map(|words| words.join(separator))
            .collect();
        Draft {
            text: paragraphs.join("\n\n") + "\n",
            words,
        }
    }

    /// Returns the name of the work.
    fn source(&self) -> &'static str {
        match self.language {
            ENGLISH => "Alice's Adventures in Wonderland, Lewis Carroll, 1865",
            JAPANESE => "吾輩は猫である, 夏目漱石, 1905",
            _ => "De finibus bonorum et malorum, Cicero, 45 BC, changed",
        }
    }
}

/// Returns the fixed sentences of a language.
fn book(language: &str) -> &'static [&'static str] {
    match language {
        ENGLISH => texts::ENGLISH,
        JAPANESE => texts::JAPANESE,
        _ => texts::LATIN,
    }
}

#[cfg(test)]
mod tests;
