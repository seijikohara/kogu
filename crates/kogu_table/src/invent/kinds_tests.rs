use super::*;

const LOCALES: [&str; 5] = ["en", "ja", "fr", "de", "es"];

fn cells(kind: &str, locale: &str) -> Vec<Cell> {
    let kind = Kind::parse(kind).unwrap();
    let create = |row| {
        let place = Place {
            seed: "a",
            row,
            column: 0,
            locale: Locale::of(locale),
        };
        kind.create(&place).unwrap()
    };
    (0..300).map(create).collect()
}

fn texts(kind: &str) -> Vec<String> {
    let cells = cells(kind, "en");
    cells.iter().map(|cell| cell.as_str().to_owned()).collect()
}

fn problem(kind: &str) -> String {
    Kind::parse(kind).unwrap_err().message
}

#[test]
fn each_type_in_the_list_creates_values() {
    for kind in SUGGESTIONS {
        for locale in LOCALES {
            for cell in cells(kind, locale) {
                assert!(!cell.as_str().is_empty(), "{kind}");
                assert!(
                    !cell.as_str().contains(['#', '{', '}', '|']),
                    "{kind}: {cell:?}"
                );
            }
        }
    }
    for name in NAMES {
        let is_offered = SUGGESTIONS
            .iter()
            .any(|kind| split(kind).unwrap().0 == *name);
        assert!(is_offered, "{name}");
    }
}

#[test]
fn numbers_are_in_their_range() {
    assert_eq!(texts("ID")[..2], ["1", "2"]);
    assert_eq!(texts("id 1000")[..2], ["1000", "1001"]);
    let numbers = texts("integer -2 .. 1");
    for number in ["-2", "-1", "0", "1"] {
        assert!(numbers.iter().any(|text| text == number));
    }
    assert!(
        numbers
            .iter()
            .all(|text| (-2..=1).contains(&text.parse::<i32>().unwrap()))
    );
    let decimals = texts("decimal -0.5..0.125");
    assert!(decimals.iter().any(|text| text.starts_with("-0.")));
    for text in decimals {
        assert_eq!(text.split_once('.').unwrap().1.len(), 3);
        assert!((-0.5..=0.125).contains(&text.parse::<f64>().unwrap()));
        assert!(is_number(&text));
    }
}

#[test]
fn a_decimal_keeps_its_digits() {
    assert_eq!(scaled(5, 2), "0.05");
    assert_eq!(scaled(-5, 2), "-0.05");
    assert_eq!(scaled(12345, 2), "123.45");
    assert_eq!(scaled(0, 2), "0.00");
}

#[test]
fn dates_are_in_their_range() {
    let days = texts("date 2024-02-28..2024-03-01");
    for day in ["2024-02-28", "2024-02-29", "2024-03-01"] {
        assert!(days.iter().any(|text| text == day), "{day}");
    }
    assert!(
        days.iter()
            .all(|day| ("2024-02-28".."2024-03-02").contains(&day.as_str()))
    );
    assert!(
        texts("date 0001-01-01..9999-12-31")
            .iter()
            .all(|day| day.len() == 10)
    );
    for text in texts("date and time 2026-01-01..2026-01-01") {
        assert!(text.starts_with("2026-01-01T"));
        assert!(text.parse::<jiff::Timestamp>().is_ok(), "{text}");
    }
    assert!(
        texts("time")
            .iter()
            .all(|time| time.parse::<jiff::civil::Time>().is_ok())
    );
}

/// RFC 9562 defines the version in the character 15 and the variant in the character 20.
#[test]
fn a_uuid_has_the_version_4() {
    assert_eq!(uuid(0), "00000000-0000-4000-8000-000000000000");
    assert_eq!(uuid(u128::MAX), "ffffffff-ffff-4fff-bfff-ffffffffffff");
}

#[test]
fn an_address_never_reaches_a_real_server() {
    for locale in LOCALES {
        let mut emails = std::collections::HashSet::new();
        for cell in cells("email", locale) {
            let (login, domain) = cell.as_str().split_once('@').unwrap();
            assert!(DOMAINS.contains(&domain));
            let is_valid = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.';
            assert!(login.chars().all(is_valid), "{login}");
            assert!(emails.insert(cell.as_str().to_owned()));
        }
    }
    for url in texts("url") {
        let host = url.strip_prefix("https://").unwrap();
        assert!(DOMAINS.contains(&host.split('/').next().unwrap()));
    }
    for address in texts("ip address") {
        let address: std::net::Ipv4Addr = address.parse().unwrap();
        let octets = address.octets();
        let networks = [[192, 0, 2], [198, 51, 100], [203, 0, 113]];
        assert!(networks.contains(&[octets[0], octets[1], octets[2]]));
    }
}

#[test]
fn choices_keep_their_type() {
    assert!(
        cells("choice 1|2", "en")
            .iter()
            .all(|cell| matches!(cell, Cell::Number(_)))
    );
    let texts = texts("choice red | |1");
    assert!(texts.iter().all(|text| text == "red" || text == "1"));
}

#[test]
fn words_have_the_number_and_the_language() {
    assert!(
        texts("words")
            .iter()
            .all(|text| text.split(' ').count() == 3)
    );
    assert!(texts("words 1").iter().all(|text| !text.contains(' ')));
    assert!(
        cells("words 3", "ja")
            .iter()
            .all(|cell| !cell.as_str().contains(' '))
    );
}

#[test]
fn a_wrong_type_explains_itself() {
    for (kind, expected) in [
        ("", "The type is empty."),
        ("colour", "The type colour does not exist."),
        ("names", "The type names does not exist."),
        ("名前", "The type 名前 does not exist."),
        ("integer 1", "The range 1 is not valid."),
        ("integer a..b", "The range a..b is not valid."),
        (
            "integer 1..99999999999999999999",
            "The range 1..99999999999999999999 is not valid.",
        ),
        (
            "integer 9..1",
            "The start of the range 9..1 is after its end.",
        ),
        ("decimal 1e3..2e3", "The range 1e3..2e3 is not valid."),
        (
            "decimal 0..0.0000000001",
            "The range 0..0.0000000001 has more than 9 digits after a decimal point.",
        ),
        (
            "date 2026-02-30..2026-03-01",
            "The range 2026-02-30..2026-03-01 is not valid.",
        ),
        ("choice", "The type choice has no value."),
        ("words 0", "The type words cannot create 0 words."),
        ("words many", "The type words cannot create many words."),
        ("id a", "The first number a is not a whole number."),
        (
            "email x",
            "The type email has no setting, but x is after it.",
        ),
        (
            "pattern [",
            "The pattern [ is not valid: unclosed character class.",
        ),
    ] {
        assert_eq!(problem(kind), expected, "{kind}");
    }
}
