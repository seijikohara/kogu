//! The meaning of the bytes at a position.

use kogu_tool::Problem;

use super::Content;

/// The longest number and the longest UTF-8 character, in bytes.
const LONGEST: usize = 8;

/// A type of a number, and the number in both byte orders. A value is `None` if the
/// document ends before the last byte.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NumberValue {
    /// The type, such as `UInt32`.
    pub name: &'static str,
    /// The size of the type, in bytes.
    pub size: u64,
    /// The number if the lowest byte is first.
    pub little: Option<String>,
    /// The number if the highest byte is first.
    pub big: Option<String>,
}

/// The values that start at a position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Values {
    /// The numbers of all types.
    pub numbers: Vec<NumberValue>,
    /// The UTF-8 character.
    pub character: Option<char>,
}

macro_rules! numbers {
    ($bytes:expr, $($type:ident $name:literal $format:literal),+ $(,)?) => {
        vec![$({
            let bytes = $bytes.first_chunk();
            NumberValue {
                name: $name,
                size: size_of::<$type>() as u64,
                little: bytes.map(|bytes| format!($format, $type::from_le_bytes(*bytes))),
                big: bytes.map(|bytes| format!($format, $type::from_be_bytes(*bytes))),
            }
        }),+]
    };
}

impl Content {
    /// Returns the values that start at a position.
    ///
    /// # Errors
    ///
    /// Returns a problem if the file is not readable any more.
    pub fn values(&self, position: u64) -> Result<Values, Problem> {
        let bytes = self.read(position..position.saturating_add(LONGEST as u64))?;
        let bytes = bytes.as_slice();
        // The debug format of a float has an exponent for very large and small numbers.
        let numbers = numbers![
            bytes,
            i8 "Int8" "{}",
            u8 "UInt8" "{}",
            i16 "Int16" "{}",
            u16 "UInt16" "{}",
            i32 "Int32" "{}",
            u32 "UInt32" "{}",
            i64 "Int64" "{}",
            u64 "UInt64" "{}",
            f32 "Float32" "{:?}",
            f64 "Float64" "{:?}",
        ];
        Ok(Values {
            numbers,
            character: character(bytes),
        })
    }
}

/// Returns the UTF-8 character at the start of the bytes.
fn character(bytes: &[u8]) -> Option<char> {
    let valid = bytes.utf8_chunks().next()?.valid();
    valid.chars().next()
}
