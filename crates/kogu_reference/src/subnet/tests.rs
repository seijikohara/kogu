use kogu_tool::{Part, Table, testing};

use super::*;

fn run(input: Input) -> Result<Report, Problem> {
    testing::run(&Subnet, input)
}

fn read(text: &str) -> Report {
    run(Input::new(READ).with("source", text)).unwrap()
}

fn table(report: &Report) -> &Table {
    let table = report.parts.iter().find_map(|part| match part {
        Part::Table(table) => Some(table),
        _ => None,
    });
    table.unwrap()
}

fn rows(report: &Report) -> Vec<Vec<&str>> {
    let rows = table(report).rows.iter();
    rows.map(|row| row.iter().map(|cell| cell.text.as_str()).collect())
        .collect()
}

fn notes(report: &Report) -> Vec<&str> {
    let notes = report.parts.iter().filter_map(|part| match part {
        Part::Note(note) => Some(note.text.as_str()),
        _ => None,
    });
    notes.collect()
}

// The numbers are from the module `ipaddress` of Python 3.15.
#[test]
fn an_ipv4_network_has_a_broadcast_address() {
    let report = read(" 10.20.30.40/20 ");
    let facts = [
        ("Network", "10.20.16.0/20"),
        ("Address", "10.20.30.40"),
        ("First host", "10.20.16.1"),
        ("Last host", "10.20.31.254"),
        ("Broadcast", "10.20.31.255"),
        ("Mask", "255.255.240.0"),
        ("Wildcard", "0.0.15.255"),
        ("Addresses", "4,096"),
        ("Reverse zone", "16.20.10.in-addr.arpa"),
        ("Purpose", "Private"),
    ];
    for (name, value) in facts {
        assert_eq!(report.fact(name), Some(value), "{name}");
    }
}

#[test]
fn an_ipv6_network_has_no_broadcast_address() {
    let report = read("2001:db8:1:2::/64");
    let facts = [
        ("Network", Some("2001:db8:1:2::/64")),
        ("Address", None),
        ("First host", Some("2001:db8:1:2::1")),
        ("Last host", Some("2001:db8:1:2:ffff:ffff:ffff:ffff")),
        ("Broadcast", None),
        ("Addresses", Some("18,446,744,073,709,551,616")),
        (
            "Reverse zone",
            Some("2.0.0.0.1.0.0.0.8.b.d.0.1.0.0.2.ip6.arpa"),
        ),
        ("Purpose", Some("Documentation")),
    ];
    for (name, value) in facts {
        assert_eq!(report.fact(name), value, "{name}");
    }
    let all = read("::/0");
    // Python: 2 ** 128.
    let count = "340,282,366,920,938,463,463,374,607,431,768,211,456";
    assert_eq!(all.fact("Addresses"), Some(count));
}

#[test]
fn a_network_with_one_address_has_no_hosts() {
    let report = read("192.0.2.10");
    assert_eq!(report.fact("Network"), Some("192.0.2.10/32"));
    assert_eq!(report.fact("First host"), None);
    assert_eq!(report.fact("Reverse name"), Some("10.2.0.192.in-addr.arpa"));
}

// RFC 2317 has the form of the name.
#[test]
fn a_small_network_has_a_classless_zone() {
    let report = read("192.0.2.200/26");
    let zone = "192/26.2.0.192.in-addr.arpa";
    assert_eq!(report.fact("Reverse zone"), Some(zone));
}

#[test]
fn a_large_network_names_its_special_blocks() {
    let report = read("192.0.0.0/8");
    let blocks = report.fact("Special blocks inside").unwrap();
    assert!(blocks.contains("192.168.0.0/16 (Private)"), "{blocks}");
    assert!(blocks.ends_with("1 more"), "{blocks}");
}

#[test]
fn a_problem_has_the_place_in_the_field() {
    let problem = run(Input::new(READ).with("source", "  192.0.2.0/40")).unwrap_err();
    assert_eq!(problem.field, Some("source"));
    assert_eq!(problem.place, Some(12..14));
    let problem = run(Input::new(READ).with("source", "192.0.2.1-9")).unwrap_err();
    assert!(problem.hint.contains("Merge"), "{}", problem.hint);
}

fn split(text: &str, prefix: i64) -> Result<Report, Problem> {
    let input = Input::new(SPLIT).with("source", text);
    run(input.with("prefix", prefix))
}

#[test]
fn a_network_splits_into_rows() {
    let report = split("192.0.2.0/24", 26).unwrap();
    assert_eq!(
        notes(&report),
        ["192.0.2.0/24 contains 4 networks with 64 addresses each."]
    );
    let rows = rows(&report);
    assert_eq!(rows.len(), 4);
    let last = [
        "192.0.2.192/26",
        "192.0.2.193",
        "192.0.2.254",
        "192.0.2.255",
    ];
    assert_eq!(rows[3], last);
    let report = split("192.0.2.4/30", 32).unwrap();
    assert_eq!(
        notes(&report),
        ["192.0.2.4/30 contains 4 networks with 1 address each."]
    );
}

#[test]
fn a_long_table_says_what_is_missing() {
    let report = split("2001:db8::/32", 64).unwrap();
    assert_eq!(table(&report).rows.len(), 65_536);
    let expected = [
        "2001:db8::/32 contains 4,294,967,296 networks with 18,446,744,073,709,551,616 addresses each.",
        "The table shows only the first 65,536 networks.",
    ];
    assert_eq!(notes(&report), expected);
    assert_eq!(notes(&split("10.0.0.0/8", 24).unwrap()).len(), 1);
    assert_eq!(table(&split("::/0", 128).unwrap()).rows.len(), 65_536);
}

#[test]
fn a_wrong_prefix_names_the_possible_numbers() {
    let problem = split("192.0.2.0/24", 20).unwrap_err();
    assert_eq!(problem.field, Some("prefix"));
    assert_eq!(problem.hint, "Select a number from 24 to 32.");
    let problem = split("192.0.2.0/24", 64).unwrap_err();
    assert_eq!(problem.message, "The prefix /64 is too large for IPv4.");
}

#[test]
fn networks_merge_and_show_their_overlaps() {
    let source = "192.0.2.0/25\n192.0.2.128/25 # second\n\n192.0.2.16/28\n192.0.2.16/28\n192.0.2.200 - 192.0.3.255\n";
    let report = run(Input::new(MERGE).with("source", source)).unwrap();
    assert_eq!(report.first_text(), "192.0.2.0/23\n");
    assert_eq!(notes(&report), ["5 entries cover 1 network."]);
    let expected = [
        ["4", "192.0.2.16/28", "Inside", "192.0.2.0/25", "1"],
        ["5", "192.0.2.16/28", "Inside", "192.0.2.0/25", "1"],
        [
            "6",
            "192.0.2.200 - 192.0.3.255",
            "Shares addresses with",
            "192.0.2.128/25",
            "2",
        ],
    ];
    assert_eq!(rows(&report), expected);
}

#[test]
fn equal_entries_are_overlaps_and_neighbors_are_not() {
    let merge = |source: &str| run(Input::new(MERGE).with("source", source)).unwrap();
    let report = merge("::1\n::1/128");
    assert_eq!(rows(&report), [["2", "::1/128", "Equal to", "::1", "1"]]);
    let report = merge("192.0.2.0/25\n192.0.2.128/25");
    assert_eq!(report.parts.len(), 2);
}

#[test]
fn a_wrong_line_has_its_place() {
    let input = Input::new(MERGE).with("source", "192.0.2.0/24\r\n  192.0.2.0/33");
    let problem = run(input).unwrap_err();
    assert_eq!(problem.place, Some(26..28));
    let problem = run(Input::new(MERGE).with("source", "# nothing")).unwrap_err();
    assert_eq!(problem.message, "The list contains no network.");
}

#[test]
fn each_address_has_its_networks() {
    let input = Input::new(CONTAINS)
        .with(
            "source",
            "192.0.2.0/24\n192.0.2.128/25\n198.51.100.1-2\n::/0",
        )
        .with(
            "addresses",
            "192.0.2.200\n192.0.2.1\n198.51.100.2\n203.0.113.1\n2001:db8::1",
        );
    let report = run(input).unwrap();
    assert_eq!(notes(&report), ["The networks contain 4 of 5 addresses."]);
    let expected = [
        [
            "192.0.2.200",
            "192.0.2.128/25",
            "192.0.2.128/25, 192.0.2.0/24",
        ],
        ["192.0.2.1", "192.0.2.0/24", "192.0.2.0/24"],
        ["198.51.100.2", "198.51.100.2/32", "198.51.100.2/32"],
        ["203.0.113.1", "None", ""],
        ["2001:db8::1", "::/0", "::/0"],
    ];
    assert_eq!(rows(&report), expected);
}

#[test]
fn a_wrong_address_names_the_second_field() {
    let input = Input::new(CONTAINS)
        .with("source", "192.0.2.0/24")
        .with("addresses", "192.0.2.1\n192.0.2.999");
    let problem = run(input).unwrap_err();
    assert_eq!(problem.field, Some("addresses"));
    assert_eq!(problem.place, Some(18..21));
}

#[test]
fn large_lists_finish() {
    let highest = "ffff:ffff:ffff:ffff:ffff:ffff:ffff:fffe";
    let source: String = (0..3000)
        .map(|index| format!("{index:x}::1-{index:x}:{}\n", &highest[5..]))
        .collect();
    let report = run(Input::new(MERGE).with("source", source.clone())).unwrap();
    assert!(notes(&report)[0].contains("only the first 400,000"));
    assert!(report.first_text().len() < 20_000_000);
    let input = Input::new(CONTAINS).with("source", source);
    let problem = run(input.with("addresses", "::1")).unwrap_err();
    assert!(problem.message.contains("200,000"), "{}", problem.message);
}

#[test]
fn a_canceled_tool_stops() {
    let control = Control::default();
    control.cancel();
    for mode in [SPLIT, MERGE, CONTAINS] {
        let input = testing::complete(&Subnet, Subnet.example(mode).unwrap());
        assert!(Subnet.run(&input, &control).unwrap_err().is_canceled());
    }
}

fn recognized(text: &str) -> Option<(Confidence, String, &'static str)> {
    let found = Subnet.recognize(Clip::Text(text))?;
    let mode = found.input.mode();
    assert!(run(found.input).is_ok());
    Some((found.confidence, found.description, mode))
}

#[test]
fn the_start_page_knows_networks() {
    let expected = "IPv4 network, 256 addresses, documentation".to_owned();
    assert_eq!(
        recognized("192.0.2.0/24"),
        Some((Confidence::Certain, expected.clone(), READ))
    );
    let mask = recognized("192.0.2.0 255.255.255.0");
    assert_eq!(mask, Some((Confidence::Likely, expected, READ)));
    let list = recognized("192.0.2.0/24\n2001:db8::/32").unwrap();
    assert_eq!(
        list,
        (
            Confidence::Certain,
            "List of 2 IP networks".to_owned(),
            MERGE
        )
    );
}

#[test]
fn other_values_are_unknown() {
    for text in [
        "192.0.2.1",
        "1/2",
        "31/12/2026",
        "192.0.2.0/33",
        "192.0.2.0/",
        "a/b",
        "192.0.2.0/24\nx",
        "https://192.0.2.1/24",
    ] {
        assert_eq!(recognized(text), None, "{text}");
    }
    assert_eq!(recognized(&"192.0.2.0/24\n".repeat(1_000_000)), None);
}

// The configuration guides of Cisco IOS use the wildcard 0.0.0.0 for one address.
#[test]
fn a_mask_without_ones_can_be_a_wildcard() {
    let note = "The mask 0.0.0.0 selects all addresses. In an access list of a router, the same \
                text is a wildcard that selects only one address.";
    let report = read("192.0.2.10 0.0.0.0");
    assert_eq!(report.fact("Network"), Some("0.0.0.0/0"));
    assert_eq!(notes(&report), [note]);
    assert_eq!(notes(&read(" 192.0.2.10/0.0.0.0 ")), [note]);
    // The network of a default route has no other meaning.
    for text in [
        "0.0.0.0 0.0.0.0",
        "0.0.0.0/0",
        "192.0.2.10/0",
        "192.0.2.10 0.0.0.255",
        "192.0.2.10 255.255.255.0",
        "192.0.2.10",
    ] {
        assert!(notes(&read(text)).is_empty(), "{text}");
    }
    let report = split("192.0.2.10 0.0.0.0", 8).unwrap();
    assert!(notes(&report).contains(&note));
    let list = "198.51.100.0/24\n192.0.2.10 0.0.0.0";
    let line = format!("Line 2: {note}");
    let report = run(Input::new(MERGE).with("source", list)).unwrap();
    assert!(notes(&report).contains(&line.as_str()));
    let input = Input::new(CONTAINS).with("source", list);
    let report = run(input.with("addresses", "203.0.113.1")).unwrap();
    assert!(notes(&report).contains(&line.as_str()));
}
