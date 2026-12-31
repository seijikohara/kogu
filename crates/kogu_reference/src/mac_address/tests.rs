use kogu_tool::{Part, testing};

use super::*;

fn run(text: &str) -> Result<Report, Problem> {
    testing::run(&MacAddress, Input::new("").with("source", text))
}

fn facts(text: &str, expected: &[(&str, Option<&str>)]) {
    let report = run(text).unwrap();
    for (name, value) in expected {
        assert_eq!(report.fact(name), *value, "{text}: {name}");
    }
}

// The registry of the IEEE assigns 00-03-93 to Apple.
#[test]
fn an_address_has_a_manufacturer_and_all_forms() {
    for text in [
        "00:03:93:aB:cd:01",
        "00-03-93-ab-cd-01",
        "0003.93ab.cd01",
        "000393abcd01",
        " 0:3:93:ab:cd:1 ",
    ] {
        facts(
            text,
            &[
                ("Manufacturer", Some("Apple")),
                ("Origin", Some("Manufacturer")),
                ("Destination", Some("One device")),
                ("Colons", Some("00:03:93:ab:cd:01")),
                ("Hyphens", Some("00-03-93-AB-CD-01")),
                ("Dots", Some("0003.93ab.cd01")),
                ("No separators", Some("000393abcd01")),
            ],
        );
    }
}

// RFC 4291, appendix A, has the address and its identifier.
#[test]
fn an_address_has_an_interface_identifier() {
    facts(
        "34-56-78-9A-BC-DE",
        &[
            ("Interface identifier", Some("36:56:78:ff:fe:9a:bc:de")),
            ("Link-local IPv6", Some("fe80::3656:78ff:fe9a:bcde")),
        ],
    );
}

#[test]
fn a_private_address_has_no_manufacturer() {
    facts(
        "02:03:93:00:00:01",
        &[
            ("Manufacturer", None),
            ("Origin", Some("Software")),
            ("Destination", Some("One device")),
        ],
    );
}

// RFC 1112 and RFC 2464 have the prefixes for multicast.
#[test]
fn a_group_address_has_a_purpose() {
    let cases = [
        ("ff:ff:ff:ff:ff:ff", "All devices"),
        ("01:00:5e:00:00:fb", "IPv4 multicast group"),
        ("33:33:00:00:00:fb", "IPv6 multicast group"),
        ("01:80:c2:00:00:00", "Protocols of switches"),
        ("03:00:00:00:00:01", "Group of devices"),
    ];
    for (text, destination) in cases {
        facts(
            text,
            &[
                ("Origin", Some("Protocol")),
                ("Destination", Some(destination)),
                ("Link-local IPv6", None),
                ("Manufacturer", None),
            ],
        );
    }
}

#[test]
fn several_addresses_are_a_table() {
    let text = "00:03:93:00:00:01\n# a comment\n02:00:00:00:00:01\nff:ff:ff:ff:ff:ff\n";
    let report = run(text).unwrap();
    let Some(Part::Table(table)) = report.parts.last() else {
        panic!("{report:?}");
    };
    let rows: Vec<Vec<_>> = table
        .rows
        .iter()
        .map(|row| row.iter().take(4).map(|cell| cell.text.as_str()).collect())
        .collect();
    let expected = [
        ["00:03:93:00:00:01", "Apple", "Manufacturer", "One device"],
        ["02:00:00:00:00:01", "", "Software", "One device"],
        ["ff:ff:ff:ff:ff:ff", "", "Protocol", "All devices"],
    ];
    assert_eq!(rows, expected);
}

#[test]
fn a_problem_shows_the_wrong_line() {
    let cases = [
        ("00:03:93:00:00", "has 5 groups instead of 6", 0..14),
        ("00:03:93:00:00:0g", "The character 'g'", 16..17),
        ("00:03:93:00:00:001", "has 3 digits", 15..18),
        ("0003.93ab.cd", "is not a MAC address", 0..12),
        ("000393abcd0", "has 11 digits instead of 12", 0..11),
        ("00:03:93:00:00:01\n00:03-93:00:00:01", "mixes", 18..35),
        ("値", "The character '値'", 0..3),
        ("00::93:00:00:01", "group is empty", 0..15),
    ];
    for (text, message, place) in cases {
        let problem = run(text).unwrap_err();
        assert!(problem.message.contains(message), "{}", problem.message);
        assert_eq!(problem.place, Some(place), "{text}");
        assert_eq!(problem.field, Some("source"));
        assert!(!problem.hint.is_empty(), "{text}");
    }
    assert!(run("\n#").unwrap_err().message.contains("no MAC address"));
}

#[test]
fn the_start_page_knows_addresses() {
    let recognized = |text: &str| {
        let found = MacAddress.recognize(Clip::Text(text))?;
        assert_eq!(found.input.text("source"), text);
        Some((found.confidence, found.description))
    };
    let certain = |text: &str| Some((Confidence::Certain, text.to_owned()));
    let apple = certain("MAC address, Apple");
    assert_eq!(recognized("00:03:93:00:00:01"), apple);
    assert_eq!(recognized("0003.9300.0001"), apple);
    let software = certain("MAC address from software");
    assert_eq!(recognized("02:00:00:00:00:01"), software);
    let group = certain("MAC address for all devices");
    assert_eq!(recognized("ff:ff:ff:ff:ff:ff"), group);
    let list = recognized("00:03:93:00:00:01\n00:03:93:00:00:02");
    assert_eq!(list, certain("List of 2 MAC addresses"));
    // A short hash or a number has the same form.
    assert_eq!(recognized("000393abcd01").unwrap().0, Confidence::Possible);
    for text in [
        "1:2:3:4:5:6",
        "0:0:5e:0:53:11",
        "0:0:5e:0:53:1\n0:0:5e:0:53:11",
    ] {
        assert_eq!(recognized(text).unwrap().0, Confidence::Possible, "{text}");
    }
    for text in [
        "12:30:45",
        "2001:db8::1",
        "00:03:93:00:00:0g",
        "a",
        "000393abcd01\nx",
    ] {
        assert_eq!(recognized(text), None, "{text}");
    }
}

#[test]
fn a_long_list_finishes() {
    let text = "00:03:93:00:00:01\n".repeat(150_000);
    let report = run(&text).unwrap();
    let has_note = |part: &Part| matches!(part, Part::Note(note) if note.tone == Tone::Caution);
    assert!(report.parts.iter().any(has_note));
}
