//! The compressed formats.

use std::io::{self, Read, Write};

use brotli::{BrotliDecompressStream, BrotliResult, BrotliState, enc::StandardAlloc};
use flate2::{
    Compression, Decompress, FlushDecompress, Status,
    bufread::GzDecoder,
    write::{DeflateEncoder, GzEncoder, ZlibEncoder},
};
use kogu_tool::{Choice, Control, Problem};
use ruzstd::decoding::{StreamingDecoder, errors::FrameDecoderError};
use structured_zstd::encoding::{CompressionLevel, StreamingEncoder};

/// The tools ask for a cancellation after each part of the data, in bytes.
const PART: usize = 65_536;
/// The base-2 logarithm of the window of Brotli. The value is the default of the command
/// `brotli` for data of an unknown length.
const BROTLI_WINDOW: u32 = 22;
const GZIP_START: &[u8] = &[0x1F, 0x8B, 0x08];
const ZSTD_START: &[u8] = &[0x28, 0xB5, 0x2F, 0xFD];
/// The length of the signature and of the length in a frame of Zstandard that contains no
/// data. RFC 8878 calls it a skippable frame.
const ZSTD_SKIP_HEAD: usize = 8;

/// A compressed format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Gzip,
    Zlib,
    Deflate,
    Brotli,
    Zstd,
}

/// How much time the compression uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Fast,
    Normal,
    Best,
}

/// Expanded data.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Expanded {
    /// The data.
    pub content: Vec<u8>,
    /// Whether the data was longer than the limit.
    pub is_cut: bool,
    /// The number of bytes after the end of the compressed data.
    pub unused: usize,
    /// The name of the file in the header of gzip.
    pub name: Option<String>,
}

impl Method {
    /// All formats in the order of the choices.
    pub const ALL: [Self; 5] = [
        Self::Gzip,
        Self::Zlib,
        Self::Deflate,
        Self::Brotli,
        Self::Zstd,
    ];

    /// Returns the value for a field.
    pub const fn choice(self) -> Choice {
        match self {
            Self::Gzip => Choice::new("gzip", "gzip"),
            Self::Zlib => Choice::new("zlib", "zlib"),
            Self::Deflate => Choice::new("deflate", "Deflate"),
            Self::Brotli => Choice::new("brotli", "Brotli"),
            Self::Zstd => Choice::new("zstd", "Zstandard"),
        }
    }

    /// Returns the format of a selected choice.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|method| method.choice().id == id)
    }

    /// Returns the extension of a file without a dot.
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Gzip => "gz",
            Self::Zlib => "zz",
            Self::Deflate => "deflate",
            Self::Brotli => "br",
            Self::Zstd => "zst",
        }
    }

    /// Returns the format of data with a signature. Only gzip and Zstandard have one.
    pub fn from_signature(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(GZIP_START) {
            Some(Self::Gzip)
        } else if bytes.starts_with(ZSTD_START) || is_zstd_skip(bytes) {
            Some(Self::Zstd)
        } else {
            None
        }
    }

    /// Compresses data. `report` receives the number of the finished bytes.
    ///
    /// # Errors
    ///
    /// Returns a problem if the user canceled the tool.
    pub fn compress(
        self,
        bytes: &[u8],
        level: Level,
        control: &Control,
        report: impl Fn(usize),
    ) -> Result<Vec<u8>, Problem> {
        let failed = |error: io::Error| {
            Problem::new(format!(
                "{} cannot compress the source. {error}.",
                self.choice().label
            ))
        };
        let write = |encoder: &mut dyn Write| -> Result<(), Problem> {
            for (index, part) in bytes.chunks(PART).enumerate() {
                control.check()?;
                encoder.write_all(part).map_err(failed)?;
                report(index * PART + part.len());
            }
            Ok(())
        };
        let deflate = Compression::new(match level {
            Level::Fast => 1,
            Level::Normal => 6,
            Level::Best => 9,
        });
        let output = Vec::new();
        match self {
            Self::Gzip => {
                let mut encoder = GzEncoder::new(output, deflate);
                write(&mut encoder)?;
                encoder.finish().map_err(failed)
            }
            Self::Zlib => {
                let mut encoder = ZlibEncoder::new(output, deflate);
                write(&mut encoder)?;
                encoder.finish().map_err(failed)
            }
            Self::Deflate => {
                let mut encoder = DeflateEncoder::new(output, deflate);
                write(&mut encoder)?;
                encoder.finish().map_err(failed)
            }
            Self::Brotli => {
                // Web servers usually use the quality 5 for content that changes.
                let quality = match level {
                    Level::Fast => 1,
                    Level::Normal => 5,
                    Level::Best => 11,
                };
                let mut encoder =
                    brotli::CompressorWriter::new(output, PART, quality, BROTLI_WINDOW);
                write(&mut encoder)?;
                encoder.finish().map_err(failed)
            }
            Self::Zstd => {
                // The levels above 19 need much more memory to expand the data.
                let level = CompressionLevel::Level(match level {
                    Level::Fast => 1,
                    Level::Normal => 3,
                    Level::Best => 19,
                });
                let mut encoder = StreamingEncoder::new(output, level);
                let length = bytes.len() as u64;
                encoder.set_pledged_content_size(length).map_err(failed)?;
                write(&mut encoder)?;
                encoder.finish().map_err(failed)
            }
        }
    }

    /// Expands data up to a limit.
    ///
    /// # Errors
    ///
    /// Returns a problem if the data is damaged, or if the user canceled the tool.
    pub fn expand(
        self,
        bytes: &[u8],
        limit: usize,
        control: &Control,
    ) -> Result<Expanded, Problem> {
        match self {
            Self::Gzip => expand_gzip(bytes, limit, control),
            Self::Zlib => expand_deflate(bytes, true, limit, control),
            Self::Deflate => expand_deflate(bytes, false, limit, control),
            Self::Brotli => expand_brotli(bytes, limit, control),
            Self::Zstd => expand_zstd(bytes, limit, control),
        }
    }

    fn damaged(self) -> Problem {
        let name = self.choice().label;
        Problem::new(format!("The {name} data is damaged."))
            .hint("Copy the data again, or select another format.")
            .in_field("source")
    }

    fn incomplete(self) -> Problem {
        let name = self.choice().label;
        Problem::new(format!("The {name} data ends too early."))
            .hint("Copy the complete data.")
            .in_field("source")
    }
}

impl Expanded {
    /// Adds data up to the limit. The function returns whether more data has a place.
    fn push(&mut self, part: &[u8], limit: usize) -> bool {
        let place = limit - self.content.len();
        self.is_cut = part.len() > place;
        self.content
            .extend_from_slice(&part[..part.len().min(place)]);
        !self.is_cut
    }

    /// Reads all data of a decoder. The function returns false at the limit.
    fn read(
        &mut self,
        mut reader: impl Read,
        limit: usize,
        control: &Control,
    ) -> Result<bool, Stop> {
        let mut part = vec![0; PART];
        loop {
            control.check()?;
            let length = match reader.read(&mut part) {
                Ok(0) => return Ok(true),
                Ok(length) => length,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error.into()),
            };
            if !self.push(&part[..length], limit) {
                return Ok(false);
            }
        }
    }
}

/// The reason why a decoder has no more data.
enum Stop {
    Canceled(Problem),
    Incomplete,
    Damaged,
}

impl From<Problem> for Stop {
    fn from(problem: Problem) -> Self {
        Self::Canceled(problem)
    }
}

impl From<io::Error> for Stop {
    fn from(error: io::Error) -> Self {
        if error.kind() == io::ErrorKind::UnexpectedEof {
            Self::Incomplete
        } else {
            Self::Damaged
        }
    }
}

impl Stop {
    fn problem(self, method: Method) -> Problem {
        match self {
            Self::Canceled(problem) => problem,
            Self::Incomplete => method.incomplete(),
            Self::Damaged => method.damaged(),
        }
    }
}

/// Expands all members of gzip data.
fn expand_gzip(bytes: &[u8], limit: usize, control: &Control) -> Result<Expanded, Problem> {
    let method = Method::Gzip;
    if !bytes.starts_with(GZIP_START) {
        return Err(no_signature(method));
    }
    let mut expanded = Expanded::default();
    let mut rest = bytes;
    while rest.starts_with(GZIP_START) {
        let mut decoder = GzDecoder::new(rest);
        let read = expanded.read(&mut decoder, limit, control);
        if !read.map_err(|stop| stop.problem(method))? {
            return Ok(expanded);
        }
        let name = decoder.header().and_then(|header| header.filename());
        if expanded.name.is_none() {
            expanded.name = name.map(|name| name.iter().copied().map(char::from).collect());
        }
        rest = decoder.into_inner();
    }
    expanded.unused = rest.len();
    Ok(expanded)
}

fn no_signature(method: Method) -> Problem {
    let name = method.choice().label;
    Problem::new(format!(
        "The data does not start with the signature of {name}."
    ))
    .hint("Select another format.")
    .in_field("source")
}

/// Expands Deflate data with or without the frame of zlib.
fn expand_deflate(
    bytes: &[u8],
    has_frame: bool,
    limit: usize,
    control: &Control,
) -> Result<Expanded, Problem> {
    let method = if has_frame {
        Method::Zlib
    } else {
        Method::Deflate
    };
    let mut expanded = Expanded::default();
    let mut decoder = Decompress::new(has_frame);
    let mut part = vec![0; PART];
    loop {
        control.check()?;
        let position = usize::try_from(decoder.total_in()).unwrap_or(usize::MAX);
        let before = decoder.total_out();
        let rest = bytes.get(position..).unwrap_or_default();
        let status = decoder
            .decompress(rest, &mut part, FlushDecompress::None)
            .map_err(|_| method.damaged())?;
        let length = usize::try_from(decoder.total_out() - before).unwrap_or(part.len());
        if !expanded.push(&part[..length], limit) {
            return Ok(expanded);
        }
        let end = usize::try_from(decoder.total_in()).unwrap_or(usize::MAX);
        match status {
            Status::StreamEnd => {
                expanded.unused = bytes.len().saturating_sub(end);
                return Ok(expanded);
            }
            _ if length == 0 && end == position => return Err(method.incomplete()),
            _ => {}
        }
    }
}

fn expand_brotli(bytes: &[u8], limit: usize, control: &Control) -> Result<Expanded, Problem> {
    let method = Method::Brotli;
    let mut expanded = Expanded::default();
    let mut state = BrotliState::new(
        StandardAlloc::default(),
        StandardAlloc::default(),
        StandardAlloc::default(),
    );
    let (mut rest, mut position, mut total) = (bytes.len(), 0, 0);
    let mut part = vec![0; PART];
    loop {
        control.check()?;
        let (mut place, mut length) = (part.len(), 0);
        let result = BrotliDecompressStream(
            &mut rest,
            &mut position,
            bytes,
            &mut place,
            &mut length,
            &mut part,
            &mut total,
            &mut state,
        );
        if !expanded.push(&part[..length], limit) {
            return Ok(expanded);
        }
        match result {
            BrotliResult::ResultSuccess => {
                expanded.unused = rest;
                return Ok(expanded);
            }
            BrotliResult::NeedsMoreOutput => {}
            BrotliResult::NeedsMoreInput => return Err(method.incomplete()),
            BrotliResult::ResultFailure => return Err(method.damaged()),
        }
    }
}

/// Returns whether data starts with a frame of Zstandard that contains no data.
fn is_zstd_skip(bytes: &[u8]) -> bool {
    matches!(bytes, [0x50..=0x5F, 0x2A, 0x4D, 0x18, ..])
}

/// Expands all frames of Zstandard data.
fn expand_zstd(bytes: &[u8], limit: usize, control: &Control) -> Result<Expanded, Problem> {
    let method = Method::Zstd;
    let mut expanded = Expanded::default();
    let mut rest = bytes;
    while Method::from_signature(rest) == Some(method) {
        if is_zstd_skip(rest) {
            let length = rest.get(4..ZSTD_SKIP_HEAD);
            let length = length.and_then(|length| length.try_into().ok());
            let length = length.map(|length| u32::from_le_bytes(length) as usize);
            let next = length.and_then(|length| rest.get(ZSTD_SKIP_HEAD.checked_add(length)?..));
            rest = next.ok_or_else(|| method.incomplete())?;
            continue;
        }
        let mut decoder = StreamingDecoder::new(rest).map_err(|error| match error {
            FrameDecoderError::DictNotProvided { dict_id } => Problem::new(format!(
                "The Zstandard data needs the dictionary {dict_id}."
            ))
            .hint("Expand the data with the program that has the dictionary.")
            .in_field("source"),
            FrameDecoderError::WindowSizeTooBig { .. } => {
                Problem::new("The Zstandard data needs more than 128 MB of memory.")
                    .hint("Expand the data with the command zstd and the option --long.")
                    .in_field("source")
            }
            _ => method.damaged(),
        })?;
        let read = expanded.read(&mut decoder, limit, control);
        if !read.map_err(|stop| stop.problem(method))? {
            return Ok(expanded);
        }
        let expected = decoder.decoder.get_checksum_from_data();
        if expected.is_some() && expected != decoder.decoder.get_calculated_checksum() {
            return Err(method.damaged());
        }
        rest = decoder.into_inner();
    }
    if rest.len() == bytes.len() {
        return Err(no_signature(method));
    }
    expanded.unused = rest.len();
    Ok(expanded)
}

#[cfg(test)]
mod tests {
    use data_encoding::BASE64;

    use super::*;

    const LIMIT: usize = 10_000_000;
    const TEXT: &str = "Kogu は道具箱です。\n";

    /// The values are the output of the modules `gzip`, `zlib`, and `compression.zstd` in
    /// Python 3.15, and of `zlib.brotliCompressSync` in Node.js.
    const EXPECTED: [(Method, &str); 5] = [
        (
            Method::Gzip,
            "H4sIAAAAAAAA//POTy9VeNy4/mXj5Ket25+v2/i4cfnjxpmPG5q4AGPaOoobAAAA",
        ),
        (
            Method::Zlib,
            "eJzzzk8vVXjcuP5l4+Snrdufr9v4uHH548aZjxuauADboBAl",
        ),
        (Method::Deflate, "885PL1V43Lj+ZePkp63bn6/b+Lhx+ePGmY8bmrgA"),
        (
            Method::Brotli,
            "Cw2AS29ndSDjga/pgZPlhbfnrrHjgafjgZnjgIIKAw==",
        ),
        (
            Method::Zstd,
            "KLUv/SAb2QAAS29ndSDjga/pgZPlhbfnrrHjgafjgZnjgIIK",
        ),
    ];

    fn bytes(text: &str) -> Vec<u8> {
        BASE64.decode(text.as_bytes()).unwrap()
    }

    fn expand(method: Method, bytes: &[u8]) -> Result<Expanded, Problem> {
        method.expand(bytes, LIMIT, &Control::default())
    }

    fn compress(method: Method, bytes: &[u8], level: Level) -> Vec<u8> {
        method
            .compress(bytes, level, &Control::default(), |_| {})
            .unwrap()
    }

    #[test]
    fn the_data_of_other_programs_is_readable() {
        for (method, text) in EXPECTED {
            let expanded = expand(method, &bytes(text)).unwrap();
            assert_eq!(expanded.content, TEXT.as_bytes(), "{method:?}");
            assert_eq!(expanded.unused, 0);
            assert!(!expanded.is_cut);
        }
    }

    #[test]
    fn data_with_several_parts_is_complete() {
        let mut two = bytes(EXPECTED[0].1);
        two.extend(bytes(EXPECTED[0].1));
        let expanded = expand(Method::Gzip, &two).unwrap();
        assert_eq!(expanded.content, TEXT.repeat(2).as_bytes());
        // Two frames of Python 3.15, with a frame without data between them.
        let frames =
            "KLUv/SAb2QAAS29ndSDjga/pgZPlhbfnrrHjgafjgZnjgIIKUCpNGAMAAABhYmMotS/9IAMZAABlbmQ=";
        let expanded = expand(Method::Zstd, &bytes(frames)).unwrap();
        assert_eq!(expanded.content, format!("{TEXT}end").as_bytes());
    }

    #[test]
    fn the_header_of_gzip_can_contain_a_name() {
        let named =
            "H4sICIBnVGkA/25vdGVzLnR4dADzzk8vVXjcuP5l4+Snrdufr9v4uHH548aZjxuauABj2jqKGwAAAA==";
        let expanded = expand(Method::Gzip, &bytes(named)).unwrap();
        assert_eq!(expanded.name.as_deref(), Some("notes.txt"));
        assert_eq!(expanded.content, TEXT.as_bytes());
    }

    #[test]
    fn data_stays_equal_after_both_directions() {
        let mut state = 1_u32;
        let mut random = || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        };
        let noise: Vec<u8> = (0..200_000).map(|_| random()).collect();
        let words: Vec<u8> = (0..200_000)
            .map(|_| b"kogu \n"[usize::from(random() % 6)])
            .collect();
        let samples: [&[u8]; 5] = [b"", b"a", TEXT.as_bytes(), &noise, &words];
        for method in Method::ALL {
            for level in [Level::Fast, Level::Normal, Level::Best] {
                for sample in samples {
                    let compressed = compress(method, sample, level);
                    let expanded = expand(method, &compressed).unwrap();
                    assert!(expanded.content == sample, "{method:?} {level:?}");
                    assert_eq!(expanded.unused, 0, "{method:?} {level:?}");
                }
            }
        }
    }

    #[test]
    fn incomplete_data_is_a_problem() {
        for method in Method::ALL {
            let compressed = compress(method, &TEXT.repeat(500).into_bytes(), Level::Normal);
            for length in 0..compressed.len() {
                assert!(
                    expand(method, &compressed[..length]).is_err(),
                    "{method:?} {length}"
                );
            }
        }
        let gzip = bytes(EXPECTED[0].1);
        let problem = expand(Method::Gzip, &gzip[..gzip.len() - 1]).unwrap_err();
        assert_eq!(problem.message, "The gzip data ends too early.");
    }

    #[test]
    fn damaged_data_does_not_stop_the_app() {
        for method in Method::ALL {
            let compressed = compress(method, &TEXT.repeat(20).into_bytes(), Level::Normal);
            for index in 0..compressed.len() {
                for change in [1, 0x80, 0xFF] {
                    let mut damaged = compressed.clone();
                    damaged[index] ^= change;
                    let _ = expand(method, &damaged);
                }
            }
        }
        // The checksum at the end of gzip data shows the damage.
        let mut gzip = bytes(EXPECTED[0].1);
        let index = gzip.len() - 8;
        gzip[index] ^= 1;
        assert_eq!(
            expand(Method::Gzip, &gzip).unwrap_err().message,
            "The gzip data is damaged."
        );
        assert!(expand(Method::Gzip, b"text").is_err());
        assert!(expand(Method::Zstd, b"text").is_err());
    }

    #[test]
    fn a_limit_stops_a_very_long_result() {
        let zeros = vec![0; 1_000_000];
        for method in Method::ALL {
            let compressed = compress(method, &zeros, Level::Fast);
            let control = Control::default();
            let expanded = method.expand(&compressed, 70_000, &control).unwrap();
            assert_eq!(expanded.content.len(), 70_000);
            assert!(expanded.is_cut, "{method:?}");
            let expanded = method.expand(&compressed, zeros.len(), &control).unwrap();
            assert!(!expanded.is_cut, "{method:?}");
            control.cancel();
            assert!(
                method
                    .expand(&compressed, LIMIT, &control)
                    .unwrap_err()
                    .is_canceled()
            );
            let problem = method.compress(&zeros, Level::Fast, &control, |_| {});
            assert!(problem.unwrap_err().is_canceled());
        }
    }

    #[test]
    fn data_after_the_end_is_counted() {
        for (method, text) in EXPECTED {
            let mut bytes = bytes(text);
            bytes.extend([0; 3]);
            assert_eq!(expand(method, &bytes).unwrap().unused, 3, "{method:?}");
        }
    }
}
