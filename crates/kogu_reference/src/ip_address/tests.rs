use kogu_tool::{Part, testing};

use super::*;

fn run(text: &str) -> Result<Report, Problem> {
    testing::run(&IpAddress, Input::new("").with("source", text))
}

fn facts(text: &str, expected: &[(&str, &str)]) -> Report {
    let report = run(text).unwrap();
    for (name, value) in expected {
        assert_eq!(report.fact(name), Some(*value), "{text}: {name}");
    }
    report
}

fn cautions(text: &str) -> Vec<String> {
    let report = run(text).unwrap();
    let notes = report.parts.into_iter().filter_map(|part| match part {
        Part::Note(note) if note.tone == Tone::Caution => Some(note.text),
        _ => None,
    });
    notes.collect()
}

// The numbers are from the module `ipaddress` of Python 3.15.
#[test]
fn an_ipv4_address_has_all_forms() {
    let report = facts(
        "192.0.2.10",
        &[
            ("Address", "192.0.2.10"),
            ("Decimal", "3221225994"),
            ("Hexadecimal", "0xc000020a"),
            ("Octal", "030000001012"),
            ("Binary", "11000000.00000000.00000010.00001010"),
            ("Reverse name", "10.2.0.192.in-addr.arpa"),
            ("Purpose", "Documentation"),
            ("IPv4-mapped", "::ffff:192.0.2.10"),
            ("6to4", "2002:c000:20a::/48"),
            ("NAT64", "64:ff9b::c000:20a"),
        ],
    );
    assert_eq!(report.fact("Zone"), None);
    assert!(cautions("192.0.2.10").is_empty());
}

#[test]
fn an_ipv6_address_has_all_forms() {
    facts(
        "2001:0DB8:0:0::1",
        &[
            ("Address", "2001:db8::1"),
            ("Full form", "2001:0db8:0000:0000:0000:0000:0000:0001"),
            ("Decimal", "42540766411282592856903984951653826561"),
            ("Hexadecimal", "0x20010db8000000000000000000000001"),
            ("Purpose", "Documentation"),
        ],
    );
    let zone = facts("[fe80::1%en0]", &[("Address", "fe80::1"), ("Zone", "en0")]);
    assert_eq!(zone.fact("Purpose"), Some("Link-local"));
}

#[test]
fn an_ipv6_address_can_contain_an_ipv4_address() {
    let cases = [
        ("::ffff:192.0.2.10", "192.0.2.10"),
        ("::ffff:c000:20a", "192.0.2.10"),
        ("::192.0.2.10", "192.0.2.10"),
        ("2002:c000:20a::1", "192.0.2.10"),
        ("64:ff9b::192.0.2.10", "192.0.2.10"),
        // RFC 5214 has the form of ISATAP.
        ("fe80::5efe:192.0.2.10", "192.0.2.10"),
        ("2001:db8::200:5efe:c000:20a", "192.0.2.10"),
    ];
    for (text, expected) in cases {
        facts(text, &[("IPv4 address", expected)]);
    }
    // The address is from the module `ipaddress` of Python, and from RFC 4380.
    facts(
        "2001:0:4136:e378:8000:63bf:3fff:fdd2",
        &[
            ("Teredo server", "65.54.227.120"),
            ("IPv4 address", "192.0.2.45"),
            ("Port", "40000"),
        ],
    );
    for text in ["::", "::1", "2001:db8::1"] {
        assert_eq!(run(text).unwrap().fact("IPv4 address"), None, "{text}");
    }
}

// RFC 4291, appendix A, has the address 34-56-78-9A-BC-DE.
#[test]
fn an_interface_identifier_can_contain_a_mac_address() {
    facts(
        "fe80::3656:78ff:fe9a:bcde",
        &[("MAC address", "34:56:78:9a:bc:de")],
    );
}

#[test]
fn numbers_are_addresses() {
    let cases = [
        ("3221225994", "192.0.2.10"),
        ("0xC000020A", "192.0.2.10"),
        ("C000020A", "192.0.2.10"),
        ("0b11000000000000000000001000001010", "192.0.2.10"),
        ("11000000 00000000 00000010 00001010", "192.0.2.10"),
        ("11000000.00000000.00000010.00001010", "192.0.2.10"),
        ("42540766411282592856903984951653826561", "2001:db8::1"),
        ("0x20010db8000000000000000000000001", "2001:db8::1"),
        ("20010db8000000000000000000000001", "2001:db8::1"),
        ("10.2.0.192.in-addr.arpa.", "192.0.2.10"),
    ];
    for (text, address) in cases {
        facts(text, &[("Address", address)]);
        assert!(cautions(text).is_empty(), "{text}");
    }
}

// The results are from `inet_aton` of macOS.
#[test]
fn an_ambiguous_form_has_a_warning() {
    let cases = [
        ("010.0.0.1", "8.0.0.1", Some("10.0.0.1")),
        ("0300.0.2.10", "192.0.2.10", None),
        ("030000001012", "192.0.2.10", None),
        ("0x7f.1", "127.0.0.1", None),
        ("127.1", "127.0.0.1", None),
        ("192.0.522", "192.0.2.10", None),
        ("001.002.003.004", "1.2.3.4", None),
        ("192.0.2.08", "192.0.2.8", None),
    ];
    for (text, address, decimal) in cases {
        let report = facts(text, &[("Address", address)]);
        assert_eq!(report.fact("With decimal numbers"), decimal, "{text}");
        assert_eq!(cautions(text).len(), 1, "{text}");
    }
    let text = &cautions("010.0.0.1")[0];
    assert!(
        text.contains("8.0.0.1") && text.contains("10.0.0.1"),
        "{text}"
    );
}

#[test]
fn a_problem_explains_the_next_step() {
    let problem = |text: &str| {
        let problem = run(text).unwrap_err();
        assert_eq!(problem.field, Some("source"), "{text}");
        problem
    };
    assert!(problem("192.0.2.0/24").hint.contains("Subnet"));
    assert_eq!(problem(" 192.0.2.256").place, Some(9..12));
    assert!(problem("fe80::1%").message.contains("zone"));
    assert!(
        problem("340282366920938463463374607431768211456")
            .message
            .contains("too large")
    );
    for text in [
        "example.com",
        "1.2.3.4.5",
        "0x",
        "0b2",
        "値",
        "1..2",
        "0x100000000000000000000000000000000",
    ] {
        problem(text);
    }
}

#[test]
fn the_start_page_knows_addresses() {
    let recognized = |text: &str| {
        let found = IpAddress.recognize(Clip::Text(text))?;
        assert_eq!(found.input.text("source"), text);
        Some((found.confidence, found.description))
    };
    let expected = |text: &str| Some((Confidence::Likely, text.to_owned()));
    assert_eq!(
        recognized("192.0.2.1"),
        expected("IPv4 address, documentation")
    );
    assert_eq!(
        recognized("fe80::1%en0"),
        expected("IPv6 address, link-local")
    );
    let name = recognized("10.2.0.192.in-addr.arpa");
    assert_eq!(name, expected("Reverse name of 192.0.2.10"));
    for text in [
        "3221225994",
        "010.0.0.1",
        "127.1",
        "192.0.2.0/24",
        "C000020A",
        "12:30",
    ] {
        assert_eq!(recognized(text), None, "{text}");
    }
}
