//! The results for numbers without a fraction.

use kogu_tool::{Cell, Column, Fact, Report, Table, Tone};
use num_bigint::{BigInt, BigUint, Sign};

/// The sizes of the numbers in most programming languages, in bits.
const WIDTHS: [u64; 5] = [8, 16, 32, 64, 128];
/// The most digits of a number that also has its groups next to it.
const GROUPED_LENGTH: usize = 160;
/// The longest number inside a sentence.
const QUOTED_LENGTH: usize = 40;
/// The first character that is not a control character.
const FIRST_CHARACTER: u32 = 0x20;

/// Returns all bases and the bits of a number. The base is the base of the source. A
/// width of `None` means that the number has no limit.
pub(super) fn describe(
    mut report: Report,
    source: &BigInt,
    base: u32,
    width: Option<u64>,
    is_signed: bool,
) -> Report {
    let value = match width {
        None => source.clone(),
        Some(width) => {
            let value = fit(source, width, is_signed);
            // The digits of another base than 10 are the bits of the number.
            let is_pattern = base != 10 && source.sign() != Sign::Minus && source.bits() <= width;
            if value != *source && !is_pattern {
                report = report.note(Tone::Caution, overflow(source, &value, width, is_signed));
            }
            value
        }
    };
    let bits = width.map(|width| pattern(&value, width));
    // A number with a width shows its bits, so a negative number has no minus sign.
    let digits = |radix| match &bits {
        Some(bits) => bits.to_str_radix(radix),
        None => value.to_str_radix(radix),
    };
    let grouped = |name: &str, text: String, size: usize, separator: char| {
        let note = group(&text, size, separator);
        Fact::new(name, text).note(note)
    };
    let mut bases = vec![
        grouped("Decimal", value.to_string(), 3, ','),
        grouped("Hexadecimal", digits(16), 4, ' '),
        grouped("Binary", digits(2), 4, ' '),
        grouped("Octal", digits(8), 3, ' '),
        Fact::new("Base 36", digits(36)),
    ];
    if let Some(character) = character(&value) {
        let code = format!("U+{:04X}", u32::from(character));
        bases.push(Fact::new("Character", character).note(code));
    }
    report = report.facts("Bases", bases);
    let fitting = WIDTHS.into_iter().find(|width| {
        let is_signed = value.sign() == Sign::Minus;
        fit(&value, *width, is_signed) == value
    });
    match width.or(fitting) {
        Some(width) => describe_bits(report, &value, width),
        None => report.facts(
            "Bits",
            vec![Fact::new("Bit length", value.bits().to_string())],
        ),
    }
}

fn describe_bits(report: Report, value: &BigInt, width: u64) -> Report {
    let bits = pattern(value, width);
    let length = usize::try_from(width / 8).unwrap_or_default();
    let mut bytes = bits.to_bytes_le();
    bytes.resize(length, 0);
    let hexadecimal = |bytes: &mut dyn Iterator<Item = &u8>| -> String {
        bytes.map(|byte| format!("{byte:02x}")).collect()
    };
    let magnitude = BigInt::from(value.magnitude().clone());
    let complement = pattern(&-magnitude.clone(), width).to_bytes_le();
    let mut complement = complement;
    complement.resize(length, 0);
    let mut facts = vec![
        Fact::new("Signed", fit(value, width, true).to_string()),
        Fact::new("Unsigned", bits.to_string()),
        Fact::new(
            "Two's complement",
            hexadecimal(&mut complement.iter().rev()),
        )
        .note(format!("the bits of {}", -magnitude)),
    ];
    if length > 1 {
        let swapped = BigUint::from_bytes_be(&bytes).to_string();
        facts.push(Fact::new("Swapped bytes", hexadecimal(&mut bytes.iter())).note(swapped));
    }
    facts.push(Fact::new("Set bits", bits.count_ones().to_string()));
    facts.push(Fact::new("Bit length", bits.bits().to_string()));
    match <[u8; 4]>::try_from(bytes.as_slice()) {
        Ok(bytes) => facts.push(Fact::new(
            "As a 32-bit float",
            format!("{:?}", f32::from_le_bytes(bytes)),
        )),
        Err(_) => {
            if let Ok(bytes) = <[u8; 8]>::try_from(bytes.as_slice()) {
                let number = f64::from_le_bytes(bytes);
                facts.push(Fact::new("As a 64-bit float", format!("{number:?}")));
            }
        }
    }
    let rows = bytes.iter().enumerate().rev().map(|(index, byte)| {
        let last = index * 8;
        vec![
            Cell::ordered(format!("{} to {last}", last + 7), last as f64),
            format!("{:04b} {:04b}", byte >> 4, byte & 0xF).into(),
            format!("{byte:02x}").into(),
            Cell::ordered(byte.to_string(), f64::from(*byte)),
        ]
    });
    let table = Table {
        title: "Bytes".to_owned(),
        columns: vec![
            Column::new("Bits"),
            Column::code("Binary"),
            Column::code("Hexadecimal"),
            Column::number("Decimal"),
        ],
        rows: rows.collect(),
    };
    report.facts(format!("In {width} bits"), facts).with(table)
}

/// Returns the lowest bits of a number as a number without a sign.
fn pattern(value: &BigInt, width: u64) -> BigUint {
    let size = BigInt::from(1) << width;
    let rest = ((value % &size) + &size) % &size;
    rest.magnitude().clone()
}

/// Returns the number that the lowest bits of `value` mean.
fn fit(value: &BigInt, width: u64, is_signed: bool) -> BigInt {
    let bits = pattern(value, width);
    let is_negative = is_signed && bits.bit(width - 1);
    let bits = BigInt::from(bits);
    if is_negative {
        bits - (BigInt::from(1) << width)
    } else {
        bits
    }
}

fn overflow(source: &BigInt, value: &BigInt, width: u64, is_signed: bool) -> String {
    let source = source.to_string();
    let source = if source.len() > QUOTED_LENGTH {
        "The number"
    } else {
        &source
    };
    let kind = if is_signed { "with" } else { "without" };
    format!(
        "{source} does not fit into {width} bits {kind} a sign. The lowest {width} bits are \
         {value}."
    )
}

/// Returns the character with the number, if it is visible.
fn character(value: &BigInt) -> Option<char> {
    let number = u32::try_from(value).ok()?;
    let character = char::from_u32(number).filter(|c| !c.is_control())?;
    (number >= FIRST_CHARACTER).then_some(character)
}

/// Returns the digits in groups, or an empty text for a short or a long number.
fn group(text: &str, size: usize, separator: char) -> String {
    let (sign, digits) = match text.strip_prefix('-') {
        Some(digits) => ("-", digits),
        None => ("", text),
    };
    if digits.len() <= size || digits.len() > GROUPED_LENGTH {
        return String::new();
    }
    let mut grouped = sign.to_owned();
    for (index, digit) in digits.char_indices() {
        if index > 0 && (digits.len() - index).is_multiple_of(size) {
            grouped.push(separator);
        }
        grouped.push(digit);
    }
    grouped
}
