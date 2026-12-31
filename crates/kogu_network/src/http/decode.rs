//! The compression of a body.

use std::io::{self, Read};

use flate2::read::{DeflateDecoder, MultiGzDecoder, ZlibDecoder};
use ruzstd::decoding::StreamingDecoder;

/// The size of the buffer for Brotli, in bytes.
const BROTLI_BUFFER: usize = 4096;

/// A body without compression.
#[derive(Debug, PartialEq, Eq)]
pub struct Decoded {
    /// The bytes. A damaged or a very long body has only its start.
    pub bytes: Vec<u8>,
    /// Why the bytes are not complete.
    pub fault: Option<Fault>,
}

/// Why a body is not complete.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The body is longer than the limit.
    TooLong,
    /// The compressed data is damaged.
    Damaged,
    /// Kogu does not know the method.
    Unknown,
}

/// Decodes a body with the methods in the header `Content-Encoding`. The server applied the
/// last method last.
pub fn decode(body: Vec<u8>, methods: &str, limit: usize) -> Decoded {
    let mut decoded = Decoded {
        bytes: body,
        fault: None,
    };
    for method in methods.split(',').rev().map(str::trim) {
        if decoded.fault.is_some() || decoded.bytes.is_empty() {
            break;
        }
        let source = decoded.bytes.as_slice();
        decoded = match method.to_ascii_lowercase().as_str() {
            "" | "identity" => continue,
            "gzip" | "x-gzip" => read(MultiGzDecoder::new(source), limit),
            "deflate" => deflate(source, limit),
            "br" => read(brotli::Decompressor::new(source, BROTLI_BUFFER), limit),
            "zstd" => zstd(source, limit),
            _ => Decoded {
                fault: Some(Fault::Unknown),
                bytes: decoded.bytes,
            },
        };
    }
    decoded
}

/// Reads all bytes up to the limit. One more byte shows that the content is longer.
fn read(decoder: impl Read, limit: usize) -> Decoded {
    let mut bytes = Vec::new();
    let result = decoder.take(limit as u64 + 1).read_to_end(&mut bytes);
    let fault = if bytes.len() > limit {
        bytes.truncate(limit);
        Some(Fault::TooLong)
    } else {
        result.is_err().then_some(Fault::Damaged)
    };
    Decoded { bytes, fault }
}

/// Decodes `deflate`. The standard requires the zlib format, but some servers send the data
/// without its header.
fn deflate(source: &[u8], limit: usize) -> Decoded {
    let decoded = read(ZlibDecoder::new(source), limit);
    if decoded.fault == Some(Fault::Damaged) && decoded.bytes.is_empty() {
        return read(DeflateDecoder::new(source), limit);
    }
    decoded
}

/// Decodes all frames of Zstandard data.
fn zstd(source: &[u8], limit: usize) -> Decoded {
    read(
        Frames {
            rest: source,
            decoder: None,
        },
        limit,
    )
}

struct Frames<'a> {
    rest: &'a [u8],
    decoder: Option<StreamingDecoder<&'a [u8], ruzstd::decoding::FrameDecoder>>,
}

impl Read for Frames<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        loop {
            if let Some(decoder) = &mut self.decoder {
                let length = decoder.read(buffer)?;
                if length > 0 || buffer.is_empty() {
                    return Ok(length);
                }
                self.rest = decoder.get_ref();
                self.decoder = None;
            }
            if self.rest.is_empty() {
                return Ok(0);
            }
            self.decoder = Some(StreamingDecoder::new(self.rest).map_err(io::Error::other)?);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::*;

    const LIMIT: usize = 1000;

    #[test]
    fn each_method_returns_the_text() {
        // `gzip -n`, `zlib.compress`, `zlib.compressobj(wbits=-15)`, and `zstd.compress` in
        // Python 3.14, and `zlib.brotliCompressSync` in Node.js wrote the values.
        let values = [
            (
                "gzip",
                "1f8b0800000000000003cb48cdc9c957c84090008088f9e511000000",
            ),
            ("deflate", "789ccb48cdc9c957c84090003a2e067d"),
            ("deflate", "cb48cdc9c957c8409000"),
            ("br", "1b1000f88d946ede445586966c206f014f1c601c"),
            ("zstd", "28b52ffd20116500003068656c6c6f200100314a11"),
        ];
        for (method, hex) in values {
            let body = data_encoding::HEXLOWER.decode(hex.as_bytes()).unwrap();
            let decoded = decode(body.clone(), method, LIMIT);
            assert_eq!(decoded.bytes, b"hello hello hello", "{method}");
            assert_eq!(decoded.fault, None, "{method}");
            if method == "zstd" {
                let decoded = decode([body.clone(), body].concat(), method, LIMIT);
                assert_eq!(decoded.bytes.len(), 34);
            }
        }
    }

    #[test]
    fn a_long_body_stops_at_the_limit() {
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
        encoder.write_all(&[0; 100_000]).unwrap();
        let decoded = decode(encoder.finish().unwrap(), "gzip", LIMIT);
        assert_eq!(decoded.bytes.len(), LIMIT);
        assert_eq!(decoded.fault, Some(Fault::TooLong));
    }

    #[test]
    fn a_damaged_body_and_an_unknown_method_have_a_fault() {
        assert_eq!(
            decode(b"abc".to_vec(), "gzip", LIMIT).fault,
            Some(Fault::Damaged)
        );
        assert_eq!(
            decode(b"abc".to_vec(), "zstd", LIMIT).fault,
            Some(Fault::Damaged)
        );
        let unknown = decode(b"abc".to_vec(), "dcz", LIMIT);
        assert_eq!(
            (unknown.bytes.as_slice(), unknown.fault),
            (&b"abc"[..], Some(Fault::Unknown))
        );
        assert_eq!(decode(b"abc".to_vec(), "identity", LIMIT).fault, None);
        assert_eq!(decode(Vec::new(), "gzip", LIMIT).fault, None);
    }
}
