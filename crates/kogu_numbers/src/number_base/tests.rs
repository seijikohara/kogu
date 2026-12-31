//! The expected values are from `int`, `struct`, and `decimal` of Python 3.

use kogu_tool::{
    Clip, Confidence, Input, Part, Problem, Report, Tone, Tool as _,
    testing::{self, run},
};

use super::NumberBase;

fn input(source: &str) -> Input {
    Input::new("").with("source", source)
}

fn read(source: &str) -> Result<Report, Problem> {
    run(&NumberBase, input(source))
}

fn sized(source: &str, width: &'static str, is_signed: bool) -> Report {
    let input = input(source).with_choice("width", width);
    run(&NumberBase, input.with("is_signed", is_signed)).unwrap()
}

fn decimal(source: &str) -> String {
    let report = read(source).unwrap_or_else(|problem| panic!("{source}: {problem:?}"));
    report.fact("Decimal").unwrap().to_owned()
}

fn cautions(report: &Report) -> String {
    let notes = report.parts.iter().filter_map(|part| match part {
        Part::Note(note) if note.tone == Tone::Caution => Some(note.text.as_str()),
        _ => None,
    });
    notes.collect::<Vec<_>>().join("\n")
}

#[test]
fn a_number_has_all_bases() {
    let report = read("0xDEADBEEF").unwrap();
    assert_eq!(report.fact("Decimal"), Some("3735928559"));
    assert_eq!(report.fact("Hexadecimal"), Some("deadbeef"));
    assert_eq!(report.fact("Octal"), Some("33653337357"));
    assert_eq!(
        report.fact("Binary"),
        Some("11011110101011011011111011101111")
    );
    assert_eq!(report.fact("Base 36"), Some("1ps9wxb"));
    assert_eq!(report.fact("Signed"), Some("-559038737"));
    assert_eq!(report.fact("Swapped bytes"), Some("efbeadde"));
    assert_eq!(report.fact("Set bits"), Some("24"));
    let Some(Part::Facts(bases)) = report
        .parts
        .iter()
        .find(|part| matches!(part, Part::Facts(_)))
    else {
        panic!("{report:?}");
    };
    assert_eq!(bases.facts[0].note, "3,735,928,559");
    assert_eq!(bases.facts[1].note, "dead beef");
    assert_eq!(
        bases.facts[2].note,
        "1101 1110 1010 1101 1011 1110 1110 1111"
    );
}

#[test]
fn a_number_has_no_highest_value() {
    let report = read("0x100000000000000000000000000000000000000000000000000").unwrap();
    assert_eq!(
        report.fact("Decimal"),
        Some("1606938044258990275541962092341162602522202993782792835301376")
    );
    assert_eq!(
        report.fact("Base 36"),
        Some("bnklg118comha6gqury14067gur54n8won6guf4")
    );
    assert_eq!(report.fact("Bit length"), Some("201"));
    assert!(read(&"9".repeat(100_000)).is_ok());
    assert!(read(&"9".repeat(100_001)).is_err());
}

#[test]
fn a_text_can_have_many_forms() {
    for source in [
        "255",
        "0xff",
        "0XFF",
        "FFh",
        "ff",
        "0b1111_1111",
        "0o377",
        "+255",
        "0x00ff",
    ] {
        assert_eq!(decimal(source), "255", "{source}");
    }
    assert_eq!(decimal("1,234,567"), "1234567");
    assert_eq!(decimal("1 234 567"), "1234567");
    assert_eq!(decimal("-0x10"), "-16");
    assert_eq!(decimal("0"), "0");
    let based = |source: &str, base| {
        let report = run(&NumberBase, input(source).with_choice("base", base)).unwrap();
        report.fact("Decimal").unwrap().to_owned()
    };
    assert_eq!(based("kogu", "36"), "964830");
    assert_eq!(based("11", "2"), "3");
    assert_eq!(based("11", "8"), "9");
    assert_eq!(based("11", "16"), "17");
    assert_eq!(based("0b1", "16"), "177");
    assert_eq!(based("0b11", "2"), "3");
}

#[test]
fn a_wrong_digit_has_a_position() {
    let problem =
        |source: &str, base| run(&NumberBase, input(source).with_choice("base", base)).unwrap_err();
    let wrong = problem("1021", "2");
    assert_eq!(wrong.message, "The character 2 is not a digit of base 2.");
    assert_eq!((wrong.field, wrong.place), (Some("source"), Some(2..3)));
    assert_eq!(problem(" 0x1g", "detect").place, Some(4..5));
    assert_eq!(problem("kogu", "detect").place, Some(0..1));
    assert_eq!(problem("0x", "detect").message, "The text has no digits.");
    assert!(problem("3,14", "detect").message.contains("comma"));
    assert!(problem("1.2.3", "detect").place.is_some());
}

#[test]
fn a_width_changes_the_value() {
    let report = sized("-5", "8", true);
    assert_eq!(report.fact("Decimal"), Some("-5"));
    assert_eq!(report.fact("Hexadecimal"), Some("fb"));
    assert_eq!(report.fact("Unsigned"), Some("251"));
    assert_eq!(cautions(&report), "");
    let report = sized("0xff", "8", true);
    assert_eq!(report.fact("Decimal"), Some("-1"));
    assert_eq!(cautions(&report), "");
    let report = sized("300", "8", false);
    assert_eq!(report.fact("Decimal"), Some("44"));
    assert!(cautions(&report).contains("300 does not fit"), "{report:?}");
    assert!(cautions(&sized("128", "8", true)).contains("-128"));
    assert_eq!(cautions(&sized("-128", "8", true)), "");
    assert!(cautions(&sized("-1", "16", false)).contains("65535"));
    assert_eq!(sized("-5", "16", true).fact("Hexadecimal"), Some("fffb"));
    let report = sized("5", "8", false);
    assert_eq!(report.fact("Two's complement"), Some("fb"));
    assert_eq!(report.fact("Swapped bytes"), None);
    let small = sized("0x0001f9f0", "32", false);
    assert_eq!(small.fact("As a 32-bit float"), Some("1.81496e-40"));
    let report = sized("0x40490fdb", "32", false);
    assert_eq!(report.fact("As a 32-bit float"), Some("3.1415927"));
    let Some(Part::Table(bits)) = report.parts.last() else {
        panic!("{report:?}");
    };
    let row: Vec<_> = bits.rows[0].iter().map(|cell| cell.text.as_str()).collect();
    assert_eq!(row, ["31 to 24", "0100 0000", "40", "64"]);
    assert_eq!(bits.rows.len(), 4);
    assert_eq!(
        sized("1", "128", true).fact("Two's complement").unwrap(),
        "f".repeat(32)
    );
}

#[test]
fn a_number_can_be_a_character() {
    assert_eq!(read("0x1F9F0").unwrap().fact("Character"), Some("🧰"));
    assert_eq!(read("65").unwrap().fact("Character"), Some("A"));
    for source in ["0", "31", "127", "0xD800", "0x110000", "-65"] {
        assert_eq!(read(source).unwrap().fact("Character"), None, "{source}");
    }
}

/// Returns the facts of the 32-bit and of the 64-bit number.
fn floats(source: &str) -> [Vec<(String, String)>; 2] {
    let report = read(source).unwrap_or_else(|problem| panic!("{source}: {problem:?}"));
    let lists = report.parts.iter().filter_map(|part| match part {
        Part::Facts(facts) => Some(facts),
        _ => None,
    });
    let lists = lists.map(|list| {
        let facts = list.facts.iter();
        facts
            .map(|fact| (fact.name.clone(), fact.value.clone()))
            .collect()
    });
    let lists: Vec<_> = lists.collect();
    lists.try_into().unwrap()
}

#[test]
fn a_decimal_number_has_the_form_of_ieee_754() {
    let value = |facts: &[(String, String)], name: &str| {
        let fact = facts.iter().find(|(fact, _)| fact == name);
        fact.unwrap_or_else(|| panic!("{name}")).1.clone()
    };
    let [double, single] = floats("0.1");
    assert_eq!(value(&double, "Hexadecimal"), "3fb999999999999a");
    assert_eq!(
        value(&double, "Stored value"),
        "0.1000000000000000055511151231257827021181583404541015625"
    );
    assert_eq!(value(&double, "Error"), "5.551e-18");
    assert_eq!(value(&double, "Exponent"), "-4");
    assert_eq!(value(&double, "Sign"), "0");
    assert_eq!(value(&single, "Hexadecimal"), "3dcccccd");
    assert_eq!(
        value(&single, "Stored value"),
        "0.100000001490116119384765625"
    );
    assert_eq!(value(&single, "Error"), "1.490e-9");
    let [double, single] = floats("3.14159");
    assert_eq!(value(&double, "Error"), "-1.174e-16");
    assert_eq!(value(&single, "Error"), "1.184e-7");
    let [double, _] = floats("-2.5");
    assert_eq!(value(&double, "Error"), "0");
    assert_eq!(value(&double, "Sign"), "1");
    assert_eq!(
        value(&double, "Fraction"),
        "0100000000000000000000000000000000000000000000000000"
    );
    let [double, single] = floats("16777217.0");
    assert_eq!(value(&double, "Error"), "0");
    assert_eq!(value(&single, "Error"), "-1.000e0");
    let [double, single] = floats("1.0e39");
    assert_eq!(value(&double, "Error"), "-6.029e22");
    assert_eq!(value(&single, "Stored value"), "Infinity");
    assert_eq!(
        value(&floats("1e-320")[0], "Hexadecimal"),
        "00000000000007e8"
    );
    assert_eq!(value(&floats("NaN")[0], "Stored value"), "NaN");
    assert_eq!(value(&floats("-Infinity")[1], "Hexadecimal"), "ff800000");
    assert!(cautions(&read("1e+39").unwrap()).contains("32-bit"));
    // The exponent must not create a number with billions of digits.
    assert!(read("1e-999999999").is_ok());
    assert!(read("1.5e99999999999999999999").is_ok());
    assert_eq!(value(&floats("0.0")[0], "Error"), "0");
}

#[test]
fn the_start_page_recognizes_numbers() {
    let recognize = |text: &str| {
        let recognition = NumberBase.recognize(Clip::Text(text))?;
        Some((recognition.confidence, recognition.description))
    };
    assert_eq!(
        recognize("0xff"),
        Some((Confidence::Likely, "Hexadecimal number, 255".to_owned()))
    );
    assert_eq!(recognize("0b11").unwrap().1, "Binary number, 3");
    assert_eq!(recognize("0o17").unwrap().1, "Octal number, 15");
    assert_eq!(
        recognize("1234"),
        Some((Confidence::Possible, "Decimal number".to_owned()))
    );
    for text in ["ff", "0x", "0xzz", "1.5", "12 34", "abc", "-", "0x1 0x2"] {
        assert_eq!(recognize(text), None, "{text}");
    }
    testing::check(&[Box::new(NumberBase)]);
}
