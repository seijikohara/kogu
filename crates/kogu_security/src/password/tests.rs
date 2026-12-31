use std::collections::BTreeSet;

use kogu_tool::{Input, Meter, Part, Report, Text, Tone, Tool as _, Trigger, testing};

use super::*;

fn run(input: Input) -> Report {
    testing::run(&Password, input).unwrap()
}

fn create(form: &'static str) -> Input {
    Input::new(CREATE).with_choice("form", form)
}

fn check(password: &str) -> Report {
    run(Input::new(CHECK).with("source", password))
}

fn text(report: &Report) -> &Text {
    let text = report.parts.iter().find_map(|part| match part {
        Part::Text(text) => Some(text),
        _ => None,
    });
    text.unwrap()
}

fn meter(report: &Report) -> &Meter {
    let meter = report.parts.iter().find_map(|part| match part {
        Part::Meter(meter) => Some(meter),
        _ => None,
    });
    meter.unwrap()
}

fn notes(report: &Report) -> Vec<(Tone, &str)> {
    let notes = report.parts.iter().filter_map(|part| match part {
        Part::Note(note) => Some((note.tone, note.text.as_str())),
        _ => None,
    });
    notes.collect()
}

#[test]
fn the_defaults_create_five_strong_passwords() {
    let report = run(Input::new(CREATE));
    let text = text(&report);
    assert!(text.is_secret);
    assert_eq!(text.title, "Passwords");
    let passwords: BTreeSet<_> = text.content.lines().collect();
    assert_eq!(passwords.len(), 5);
    for password in passwords {
        assert_eq!(password.len(), 20);
        assert!(password.bytes().all(|byte| byte.is_ascii_graphic()));
        assert!(password.contains(|c: char| c.is_ascii_lowercase()));
        assert!(password.contains(|c: char| c.is_ascii_uppercase()));
        assert!(password.contains(|c: char| c.is_ascii_digit()));
        assert!(password.contains(|c: char| c.is_ascii_punctuation()));
    }
    // Python counted the passwords with exact numbers: 129.4 bits.
    assert_eq!(meter(&report).value, "129 bits");
    assert_eq!(meter(&report).tone, Tone::Good);
    assert!((meter(&report).share - 1.0).abs() < f32::EPSILON);
    assert_eq!(notes(&report), []);
}

#[test]
fn each_switch_changes_the_characters() {
    let input = create("characters")
        .with("length", 128_i64)
        .with("amount", 50_i64);
    let letters = input
        .clone()
        .with("has_symbols", false)
        .with("has_digits", false);
    let report = run(letters);
    let is_letter = |c: char| c.is_ascii_alphabetic() || c == '\n';
    assert!(report.first_text().chars().all(is_letter));
    assert!(report.first_text().contains(['O', 'l', 'I']));

    let report = run(input.with("avoids_similar", true));
    assert!(!report.first_text().contains(['0', 'O', '1', 'l', 'I']));
    assert!(report.first_text().contains(['2', '9']));
    // 50 passwords have 6,400 characters, so each symbol occurs.
    for symbol in create::SYMBOLS.chars() {
        assert!(report.first_text().contains(symbol), "{symbol}");
    }
}

/// Python counted the passwords with exact numbers.
#[test]
fn the_strength_counts_only_passwords_with_all_types() {
    let input = create("characters").with("length", 4_i64);
    let report = run(input.clone().with("amount", 50_i64));
    for password in report.first_text().lines() {
        assert_eq!(password.len(), 4);
        assert!(password.contains(|c: char| c.is_ascii_digit()));
        assert!(password.contains(|c: char| c.is_ascii_punctuation()));
    }
    assert_eq!(meter(&report).value, "22 bits");
    assert_eq!(meter(&report).tone, Tone::Bad);
    assert_eq!(notes(&report)[0].0, Tone::Caution);

    let longest = run(input.clone().with("length", 128_i64));
    assert_eq!(meter(&longest).value, "828 bits");
    let letters = input
        .with("length", 8_i64)
        .with("has_symbols", false)
        .with("has_digits", false);
    let report = run(letters);
    assert_eq!(meter(&report).value, "45 bits");
    assert_eq!(meter(&report).tone, Tone::Caution);
}

#[test]
fn words_come_from_the_list() {
    let report = run(create("words"));
    assert_eq!(text(&report).title, "Passphrases");
    assert!(text(&report).is_secret);
    let words: BTreeSet<_> = create::words().into_iter().collect();
    assert_eq!(report.first_text().lines().count(), 5);
    for passphrase in report.first_text().lines() {
        let parts: Vec<_> = passphrase.split('-').collect();
        assert_eq!(parts.len(), 7);
        assert!(parts.iter().all(|word| words.contains(word)));
    }
    assert_eq!(meter(&report).value, "70 bits");
    assert_eq!(meter(&report).tone, Tone::Good);
    assert_eq!(notes(&report), []);

    let report = run(create("words").with("words", 3_i64));
    assert_eq!(meter(&report).value, "30 bits");
    let (tone, text) = notes(&report)[0];
    assert_eq!(tone, Tone::Caution);
    assert!(text.contains("words"), "{text}");
}

#[test]
fn the_list_has_1024_different_words() {
    let words = create::words();
    assert_eq!(words.len(), 1024);
    for word in &words {
        assert!((3..=7).contains(&word.len()), "{word}");
        assert!(word.bytes().all(|byte| byte.is_ascii_lowercase()), "{word}");
    }
    // In an ordered list, a word directly follows the start of the word.
    for pair in words.windows(2) {
        assert!(pair[0] < pair[1], "{pair:?}");
        assert!(!pair[1].starts_with(pair[0]), "{pair:?}");
    }
}

#[test]
fn a_pin_has_digits_and_a_warning() {
    let report = run(create("pin").with("amount", 1_i64));
    assert_eq!(text(&report).title, "PIN");
    assert_eq!(report.first_text().len(), 6);
    assert!(
        report
            .first_text()
            .bytes()
            .all(|byte| byte.is_ascii_digit())
    );
    // 6 × log2(10) is 19.9.
    assert_eq!(meter(&report).value, "19 bits");
    assert_eq!(meter(&report).tone, Tone::Bad);
    let (tone, text) = notes(&report)[0];
    assert_eq!(tone, Tone::Caution);
    assert!(text.contains("limits the attempts"), "{text}");
}

/// The test counts the results of all random values, so it does not depend on chance.
#[test]
fn each_item_has_the_same_probability() {
    for amount in [1, 3, 10, 81, 89, 1000, 1024, 65_535, 65_536] {
        let mut counts = vec![0_usize; amount];
        for value in 0..=u16::MAX {
            if let Some(index) = create::index(value, amount) {
                counts[index] += 1;
            }
        }
        assert!(counts.iter().all(|count| *count == 65_536 / amount));
    }
}

#[test]
fn each_form_shows_only_its_fields() {
    let ids = |input: &Input| -> Vec<_> {
        let input = testing::complete(&Password, input.clone());
        let fields = Password.fields(&input);
        fields.iter().map(|field| field.id).collect()
    };
    let characters = [
        "form",
        "length",
        "has_symbols",
        "has_digits",
        "avoids_similar",
        "amount",
    ];
    assert_eq!(ids(&Input::new(CREATE)), characters);
    assert_eq!(ids(&create("words")), ["form", "words", "amount"]);
    assert_eq!(ids(&create("pin")), ["form", "digits", "amount"]);
    assert_eq!(ids(&Input::new(CHECK)), ["source"]);
    // A change of the form keeps the default length of the other form.
    let input = testing::complete(&Password, Input::new(CREATE));
    let input = testing::complete(&Password, input.with_choice("form", "words"));
    assert_eq!(input.number("words"), 7);
}

#[test]
fn each_mode_has_its_trigger() {
    let label = "Generate";
    let trigger = Password.trigger(&Input::new(CREATE));
    assert_eq!(trigger, Trigger::Again { label });
    assert_eq!(Password.trigger(&Input::new(CHECK)), Trigger::Live);
}

/// The documentation of zxcvbn contains the times for the password.
#[test]
fn a_weak_password_shows_the_times_and_the_reasons() {
    let report = check("password123");
    assert_eq!(notes(&report)[0], (Tone::Bad, "The password is very weak."));
    assert_eq!(meter(&report).value, "Very weak");
    let facts = [
        ("Website with a limit", "5 hours"),
        ("Website without a limit", "59 seconds"),
        ("Stolen hash, slow method", "Less than a second"),
        ("Stolen hash, fast method", "Less than a second"),
    ];
    for (name, value) in facts {
        assert_eq!(report.fact(name), Some(value), "{name}");
    }
    assert!(notes(&report).contains(&(
        Tone::Caution,
        "The password is in lists of common passwords."
    )));
    assert!(
        notes(&report)
            .iter()
            .any(|(tone, text)| *tone == Tone::Plain && text.starts_with("Add one or two words"))
    );
}

/// The tests of zxcvbn contain the reasons for the passwords.
#[test]
fn the_reason_depends_on_the_password() {
    for (password, reason) in [
        ("password", "one of the 10 most common"),
        ("test", "one of the 100 most common"),
        ("p4ssw0rd", "similar to a common password"),
    ] {
        let report = check(password);
        let has_reason = notes(&report)
            .iter()
            .any(|(tone, text)| *tone == Tone::Caution && text.contains(reason));
        assert!(has_reason, "{password}: {:?}", notes(&report));
    }
}

#[test]
fn a_strong_password_has_no_reasons() {
    let report = check("abacus-zigzag-orchid-kettle-marble-tundra-walnut");
    assert_eq!(notes(&report)[0], (Tone::Good, "The password is strong."));
    assert_eq!(notes(&report).len(), 2);
    assert_eq!(meter(&report).tone, Tone::Good);
    let slow = report.fact("Stolen hash, slow method");
    assert_eq!(slow, Some("Centuries"));
}

#[test]
fn the_check_tells_that_nothing_leaves_the_mac() {
    for password in ["a", "password123", "値", "👩‍👩‍👧‍👦", "\u{202e}abc", " "] {
        let report = check(password);
        let last = notes(&report).last().copied().unwrap();
        assert_eq!(last.0, Tone::Plain);
        assert!(last.1.contains("does not send"), "{last:?}");
    }
}

#[test]
fn a_long_password_does_not_stop_the_check() {
    for part in [
        "a", "ab", "aZ", "a4", "値", "19901231", "qwerty", "\0", "aB3$x",
    ] {
        for length in [100, 101, 1_000_000] {
            let password: String = part.chars().cycle().take(length).collect();
            let report = check(&password);
            let has_note = notes(&report)
                .iter()
                .any(|(_, text)| text.contains("first 100 characters"));
            assert_eq!(has_note, length > 100, "{part}");
        }
    }
}

#[test]
fn the_password_is_never_in_the_debug_output() {
    let secret = "a secret of the test";
    let report = check(secret);
    assert!(!format!("{report:?}").contains(secret));
    let report = run(Input::new(CREATE).with("amount", 1_i64));
    assert!(!format!("{report:?}").contains(report.first_text()));
}

#[test]
fn the_example_of_the_check_shows_a_reason() {
    let report = run(Password.example(CHECK).unwrap());
    assert!(
        notes(&report)
            .iter()
            .any(|(tone, _)| *tone == Tone::Caution)
    );
}
