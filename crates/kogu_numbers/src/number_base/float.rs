//! The results for numbers with a fraction, as IEEE 754 stores them.

use kogu_tool::{Fact, Report, Tone};
use num_bigint::BigInt;

/// The digits after the point of the smallest 64-bit number. All other numbers need fewer.
const FRACTION_DIGITS: usize = 1074;
/// The largest exponent for the calculation of the error. A larger one creates a number
/// that needs too much memory, and its stored value is zero or infinity.
const EXPONENT_LIMIT: i64 = 5000;

/// A format of IEEE 754.
struct Format {
    title: &'static str,
    name: &'static str,
    exponent_bits: usize,
    fraction_bits: usize,
    bias: i64,
}

const DOUBLE: Format = Format {
    title: "64-bit float",
    name: "64-bit",
    exponent_bits: 11,
    fraction_bits: 52,
    bias: 1023,
};
const SINGLE: Format = Format {
    title: "32-bit float",
    name: "32-bit",
    exponent_bits: 8,
    fraction_bits: 23,
    bias: 127,
};

/// Returns the 64-bit and the 32-bit form of a number.
pub(super) fn describe(text: &str) -> Report {
    let double: f64 = text.parse().unwrap_or(f64::NAN);
    let single: f32 = text.parse().unwrap_or(f32::NAN);
    let is_finite = text.ends_with(|c: char| c.is_ascii_digit() || c == '.');
    let is_zero = !mantissa(text).contains(|c: char| matches!(c, '1'..='9'));
    let mut report = Report::new();
    let values = [(&DOUBLE, double), (&SINGLE, f64::from(single))];
    for (format, value) in values {
        let size = if is_finite && value.is_infinite() {
            "large"
        } else if is_finite && value == 0.0 && !is_zero {
            "small"
        } else {
            continue;
        };
        let text = format!("The number is too {size} for a {} float.", format.name);
        report = report.note(Tone::Caution, text);
    }
    report
        .facts(
            DOUBLE.title,
            facts(&DOUBLE, text, double, format!("{:064b}", double.to_bits())),
        )
        .facts(
            SINGLE.title,
            facts(
                &SINGLE,
                text,
                f64::from(single),
                format!("{:032b}", single.to_bits()),
            ),
        )
}

fn mantissa(text: &str) -> &str {
    text.split('e').next().unwrap_or(text)
}

fn facts(format: &Format, text: &str, value: f64, bits: String) -> Vec<Fact> {
    let (sign, rest) = bits.split_at(1);
    let (exponent, fraction) = rest.split_at(format.exponent_bits);
    debug_assert_eq!(fraction.len(), format.fraction_bits);
    let stored = i64::from_str_radix(exponent, 2).unwrap_or_default();
    let exponent = match stored {
        // A stored exponent of 0 means the lowest exponent, without the hidden 1.
        0 => Fact::new("Exponent", (1 - format.bias).to_string())
            .note(format!("stored as {exponent}, without a leading 1")),
        _ if !value.is_finite() => {
            Fact::new("Exponent", exponent).note("means infinity or no number")
        }
        _ => Fact::new("Exponent", (stored - format.bias).to_string())
            .note(format!("stored as {exponent}")),
    };
    let exact = exact(value);
    let error = error(text, &exact);
    let digits = bits.len() / 4;
    let number = u64::from_str_radix(&bits, 2).unwrap_or_default();
    let meaning = if sign == "0" { "positive" } else { "negative" };
    let mut facts = vec![
        Fact::new("Stored value", exact),
        Fact::new("Hexadecimal", format!("{number:0digits$x}")),
        Fact::new("Sign", sign).note(meaning),
        exponent,
        Fact::new("Fraction", fraction),
    ];
    if let Some(error) = error {
        let fact = Fact::new("Error", error);
        facts.insert(1, fact.note("the stored value minus the number"));
    }
    facts
}

/// Returns all decimal digits of a number.
fn exact(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() {
        let sign = if value < 0.0 { "-" } else { "" };
        return format!("{sign}Infinity");
    }
    let text = format!("{value:.FRACTION_DIGITS$}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Returns the distance between the stored value and the number. `None` means that the
/// value is not finite, or that the exponent is too large.
fn error(text: &str, exact: &str) -> Option<String> {
    let (typed, stored) = (parts(text)?, parts(exact)?);
    let exponent = typed.1.min(stored.1);
    let scale = |(digits, own): (BigInt, i64)| -> Option<BigInt> {
        let distance = u32::try_from(own - exponent).ok()?;
        Some(digits * BigInt::from(10).pow(distance))
    };
    let difference = scale(stored)? - scale(typed)?;
    Some(scientific(&difference, exponent))
}

/// Returns the digits of a decimal number, and the exponent of the last digit.
fn parts(text: &str) -> Option<(BigInt, i64)> {
    let (mantissa, exponent) = text.split_once('e').unwrap_or((text, "0"));
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = format!("{whole}{fraction}").parse::<BigInt>().ok()?;
    let exponent = exponent.parse::<i64>().ok()?;
    if exponent.abs() > EXPONENT_LIMIT {
        return None;
    }
    Some((digits, exponent - i64::try_from(fraction.len()).ok()?))
}

/// Returns a number with 4 digits and an exponent, such as `5.551e-18`.
fn scientific(digits: &BigInt, exponent: i64) -> String {
    let text = digits.magnitude().to_string();
    if text == "0" {
        return text;
    }
    let sign = if *digits < BigInt::ZERO { "-" } else { "" };
    // The fraction is from 0.1 to 1, so the rounding can only add one digit.
    let fraction = format!("0.{text}").parse::<f64>().unwrap_or_default();
    let rounded = format!("{fraction:.3e}");
    let (mantissa, own) = rounded.split_once('e').unwrap_or((&rounded, "0"));
    let own = own.parse::<i64>().unwrap_or_default();
    let length = i64::try_from(text.len()).unwrap_or_default();
    format!("{sign}{mantissa}e{}", exponent + length + own)
}
