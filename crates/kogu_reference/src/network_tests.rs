//! The expected values are from the module `ipaddress` of Python 3.15.

use super::*;

fn network(text: &str) -> Network {
    Network::parse(text).unwrap()
}

fn texts(networks: impl Iterator<Item = Network>) -> Vec<String> {
    networks.map(|network| network.to_string()).collect()
}

#[test]
fn a_network_has_its_borders() {
    // The text, the network, the last address, the first host, the mask, the wildcard.
    let cases = [
        (
            "192.0.2.10/24",
            "192.0.2.0/24",
            "192.0.2.255",
            "192.0.2.1",
            "255.255.255.0",
            "0.0.0.255",
        ),
        (
            "192.0.2.200/26",
            "192.0.2.192/26",
            "192.0.2.255",
            "192.0.2.193",
            "255.255.255.192",
            "0.0.0.63",
        ),
        (
            "198.51.100.6/31",
            "198.51.100.6/31",
            "198.51.100.7",
            "198.51.100.6",
            "255.255.255.254",
            "0.0.0.1",
        ),
        (
            "203.0.113.7",
            "203.0.113.7/32",
            "203.0.113.7",
            "203.0.113.7",
            "255.255.255.255",
            "0.0.0.0",
        ),
        (
            "0.0.0.0/0",
            "0.0.0.0/0",
            "255.255.255.255",
            "0.0.0.1",
            "0.0.0.0",
            "255.255.255.255",
        ),
        (
            "2001:db8:1:2::5/64",
            "2001:db8:1:2::/64",
            "2001:db8:1:2:ffff:ffff:ffff:ffff",
            "2001:db8:1:2::1",
            "ffff:ffff:ffff:ffff::",
            "::ffff:ffff:ffff:ffff",
        ),
        (
            "2001:db8::6/127",
            "2001:db8::6/127",
            "2001:db8::7",
            "2001:db8::6",
            "ffff:ffff:ffff:ffff:ffff:ffff:ffff:fffe",
            "::1",
        ),
    ];
    for (text, expected, last, host, mask, wildcard) in cases {
        let network = network(text);
        assert_eq!(network.to_string(), expected);
        assert_eq!(network.family.address(network.last()).to_string(), last);
        assert_eq!(network.hosts().0.to_string(), host);
        assert_eq!(network.mask().to_string(), mask);
        assert_eq!(network.wildcard().to_string(), wildcard);
    }
    assert_eq!(network("192.0.2.0/24").hosts().1.to_string(), "192.0.2.254");
    assert_eq!(network("::/0").last(), u128::MAX);
}

#[test]
fn a_mask_and_a_wildcard_replace_the_prefix() {
    for text in [
        "192.0.2.0 255.255.255.0",
        "192.0.2.0/255.255.255.0",
        "192.0.2.0 \t 255.255.255.0",
        "192.0.2.9 0.0.0.255",
        "192.0.2.0 / 24",
    ] {
        assert_eq!(network(text).to_string(), "192.0.2.0/24", "{text}");
    }
    assert_eq!(network("192.0.2.9 0.0.0.0").length, 0);
    assert_eq!(network("192.0.2.9 255.255.255.255").length, 32);
    assert_eq!(
        network("2001:db8::1/ffff:ffff::").to_string(),
        "2001:db8::/32"
    );
}

#[test]
fn a_problem_shows_the_wrong_part() {
    let cases = [
        (
            "192.0.2.0/33",
            "The prefix /33 is too large for IPv4.",
            10..12,
        ),
        (
            "2001:db8::/129",
            "The prefix /129 is too large for IPv6.",
            11..14,
        ),
        (
            "192.0.2.0/",
            "The number after the slash is missing.",
            10..10,
        ),
        (
            "192.0.2.0/-1",
            "\"-1\" is not a mask of an IPv4 network.",
            10..12,
        ),
        (
            "192.0.2.0 255.0.255.0",
            "The ones in the mask 255.0.255.0 are not together.",
            10..21,
        ),
        (
            "192.0.2.0 ffff::",
            "\"ffff::\" is not a mask of an IPv4 network.",
            10..16,
        ),
        (
            "192.0.2.0 24",
            "\"24\" is not a mask of an IPv4 network.",
            10..12,
        ),
        (
            "192.0.2.300/24",
            "The number 300 in 192.0.2.300 is larger than 255.",
            8..11,
        ),
    ];
    for (text, message, place) in cases {
        let problem = Network::parse(text).unwrap_err();
        assert_eq!(problem.message, message);
        assert_eq!(problem.place, Some(place), "{text}");
        assert!(!problem.hint.is_empty());
    }
}

#[test]
fn a_network_splits_into_smaller_networks() {
    let parts = texts(network("192.0.2.0/24").split(26));
    let expected = [
        "192.0.2.0/26",
        "192.0.2.64/26",
        "192.0.2.128/26",
        "192.0.2.192/26",
    ];
    assert_eq!(parts, expected);
    assert_eq!(texts(network("192.0.2.0/24").split(24)), ["192.0.2.0/24"]);
    assert_eq!(texts(network("192.0.2.0/24").split(23)), [""; 0]);
    assert_eq!(texts(network("192.0.2.0/24").split(33)), [""; 0]);
    let last = network("ffff:ffff::/126").split(128).last().unwrap();
    assert_eq!(last.to_string(), "ffff:ffff::3/128");
    let end = network("255.255.255.254/31").split(32);
    assert_eq!(texts(end), ["255.255.255.254/32", "255.255.255.255/32"]);
    assert_eq!(network("::/0").split(128).take(3).count(), 3);
}

#[test]
fn a_range_becomes_the_fewest_networks() {
    let networks = |text: &str| texts(Span::parse(text).unwrap().networks());
    let expected = [
        "192.0.2.5/32",
        "192.0.2.6/31",
        "192.0.2.8/29",
        "192.0.2.16/28",
        "192.0.2.32/27",
        "192.0.2.64/26",
        "192.0.2.128/31",
        "192.0.2.130/32",
    ];
    assert_eq!(networks("192.0.2.5 - 192.0.2.130"), expected);
    assert_eq!(networks("192.0.2.5-130"), expected);
    assert_eq!(
        networks("::1 – ::10"),
        ["::1/128", "::2/127", "::4/126", "::8/125", "::10/128"]
    );
    assert_eq!(networks("0.0.0.0-255.255.255.255"), ["0.0.0.0/0"]);
    let highest = "ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff";
    assert_eq!(networks(&format!("::-{highest}")), ["::/0"]);
    let almost = "ffff:ffff:ffff:ffff:ffff:ffff:ffff:fffe";
    assert_eq!(networks(&format!("::1-{almost}")).len(), 254);
}

#[test]
fn a_wrong_range_has_a_place() {
    let cases = [
        (
            "192.0.2.9 - 192.0.2.5",
            "The end of the range is before its start.",
            12..21,
        ),
        ("192.0.2.9 - ::1", "The range mixes IPv4 and IPv6.", 12..15),
        (
            "192.0.2.9 - 192.0.2.256",
            "The number 256 in 192.0.2.256 is larger than 255.",
            20..23,
        ),
    ];
    for (text, message, place) in cases {
        let problem = Span::parse(text).unwrap_err();
        assert_eq!(problem.message, message);
        assert_eq!(problem.place, Some(place));
    }
}

#[test]
fn neighbors_and_parts_become_one_network() {
    let merged = |texts: &[&str]| -> Vec<String> {
        let spans: Vec<_> = texts
            .iter()
            .map(|text| Span::parse(text).unwrap())
            .collect();
        let spans = merge(&spans, &Control::default()).unwrap();
        spans
            .iter()
            .flat_map(|span| span.networks())
            .map(|network| network.to_string())
            .collect()
    };
    let networks = [
        "198.51.100.64/26",
        "192.0.2.128/26",
        "2001:db8:8000::/33",
        "192.0.2.0/25",
        "192.0.2.192/26",
        "198.51.100.0/25",
        "2001:db8::/33",
    ];
    assert_eq!(
        merged(&networks),
        ["192.0.2.0/24", "198.51.100.0/25", "2001:db8::/32"]
    );
    assert_eq!(
        merged(&["255.255.255.255", "::"]),
        ["255.255.255.255/32", "::/128"]
    );
    assert_eq!(merged(&["::/0", "ffff::/16"]), ["::/0"]);
}
