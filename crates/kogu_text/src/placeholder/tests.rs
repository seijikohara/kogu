use std::collections::HashSet;

use kogu_tool::testing::run;

use super::*;

fn draft(language: &'static str, unit: &str, amount: usize, is_first: bool, seed: u64) -> Draft {
    Sentences::new(language, is_first, Rng::with_seed(seed)).draft(unit, amount)
}

/// The passage is the standard form of "Lorem ipsum", for example in Wikipedia.
#[test]
fn the_latin_text_starts_with_the_usual_passage() {
    let passage = "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod \
                   tempor incididunt ut labore et dolore magna aliqua. Ut enim ad minim veniam, \
                   quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea commodo \
                   consequat. Duis aute irure dolor in reprehenderit in voluptate velit esse \
                   cillum dolore eu fugiat nulla pariatur. Excepteur sint occaecat cupidatat non \
                   proident, sunt in culpa qui officia deserunt mollit anim id est laborum.";
    let text = draft(LATIN, SENTENCES, 5, true, 1).text;
    assert!(text.starts_with(&format!("{passage} ")), "{text}");
    // The passage has 69 words. `wc -w` gives the same number.
    let words = draft(LATIN, WORDS, 69, true, 1);
    assert_eq!(words.text, format!("{passage}\n"));
    let other = draft(LATIN, PARAGRAPHS, 3, false, 1).text;
    assert!(!other.starts_with("Lorem"), "{other}");
}

#[test]
fn the_text_has_the_requested_amount() {
    for seed in 0..50 {
        for (language, end) in [(LATIN, '.'), (ENGLISH, '.'), (JAPANESE, '。')] {
            for amount in [1, 2, 7, 200] {
                for is_first in [true, false] {
                    let text = draft(language, PARAGRAPHS, amount, is_first, seed).text;
                    let paragraphs: Vec<_> = text.trim_end().split("\n\n").collect();
                    assert_eq!(paragraphs.len(), amount);
                    for paragraph in paragraphs {
                        assert!(paragraph.ends_with([end, '”']), "{paragraph}");
                        assert!(!paragraph.contains(['|', '\n']), "{paragraph}");
                    }
                    let words = draft(language, WORDS, amount, is_first, seed);
                    assert_eq!(words.words, amount);
                    if language != JAPANESE {
                        assert_eq!(words.text.split_whitespace().count(), amount);
                    }
                    assert!(!words.text.trim_end().ends_with([',', ';', ':', '、']));
                }
            }
        }
        let text = draft(JAPANESE, SENTENCES, 30, false, seed).text;
        assert_eq!(text.matches('。').count(), 30);
        let text = draft(LATIN, SENTENCES, 30, false, seed).text;
        assert_eq!(text.matches('.').count(), 30);
    }
}

#[test]
fn the_books_start_at_the_first_sentence() {
    let text = draft(JAPANESE, SENTENCES, 2, true, 1).text;
    assert_eq!(text, "吾輩は猫である。名前はまだ無い。\n");
    assert_eq!(draft(JAPANESE, WORDS, 4, true, 1).text, "吾輩は猫で\n");
    let text = draft(ENGLISH, WORDS, 6, true, 1).text;
    assert_eq!(text, "Alice was beginning to get very\n");
    let text = draft(ENGLISH, SENTENCES, 1, false, 1).text;
    assert!(!text.starts_with("Alice was beginning"));
}

#[test]
fn each_random_sentence_is_a_sentence() {
    let mut sentences = Sentences::new(LATIN, false, Rng::with_seed(1));
    for _ in 0..1_000 {
        let words = sentences.next();
        assert!(SENTENCE_WORDS.contains(&words.len()));
        assert!(words[0].starts_with(|letter: char| letter.is_ascii_uppercase()));
        assert!(words[words.len() - 1].ends_with('.'));
        assert_eq!(
            words.join(" ").matches(',').count(),
            usize::from(words.len() > 9)
        );
        assert_eq!(words.iter().collect::<HashSet<_>>().len(), words.len());
    }
}

#[test]
fn the_result_changes_after_each_click() {
    let input = Input::new("").with("starts_at_beginning", false);
    let first = run(&PlaceholderText, input.clone()).unwrap();
    let second = run(&PlaceholderText, input).unwrap();
    assert_ne!(first.first_text(), second.first_text());
    assert_eq!(first.first_text().matches("\n\n").count(), 2);
    let trigger = PlaceholderText.trigger(&Input::new(""));
    assert!(matches!(trigger, Trigger::Again { label: "Generate" }));
}
