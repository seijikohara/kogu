//! The end of image files.
//!
//! macOS decodes many files without an error if their end is missing. The missing part of
//! the image is then gray, black, or empty. The structure of a file shows the loss.

/// How an image file ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    /// The structure is complete, or the format has no structure that shows a loss.
    Complete,
    /// Only the mark at the end of a JPEG can be missing. A decoder must show whether the
    /// last lines are present.
    WithoutMark,
    /// A part of the file is missing.
    CutOff,
}

/// The first bytes of a JPEG 2000 file, and of a JPEG XL file with boxes.
const JP2: &[u8] = b"\0\0\0\x0cjP  \r\n\x87\n";
const JXL: &[u8] = b"\0\0\0\x0cJXL \r\n\x87\n";
/// The first bytes of a JPEG 2000 image without boxes.
const JPEG_2000_STREAM: &[u8] = &[0xff, 0x4f, 0xff, 0x51];
/// The bit of the number of a `jxlp` box that marks the last part of the image.
const JXL_LAST: u8 = 0x80;

/// Examines the structure of a JPEG, HEIC, AVIF, JPEG 2000, JPEG XL, or TIFF file. The
/// function decodes no pixels.
pub fn ending(content: &[u8]) -> Ending {
    if content.starts_with(&[0xff, 0xd8]) {
        return jpeg(content);
    }
    let is_complete = if content.get(4..8) == Some(b"ftyp") {
        visit_boxes(content, |_, _| Some(false)).is_some()
    } else if content.starts_with(JP2) {
        visit_boxes(content, |kind, body| match (kind, body) {
            (b"jp2c", Body::Known(_)) => Some(true),
            (b"jp2c", Body::Rest(stream)) => is_stream_complete(stream).then_some(true),
            _ => Some(false),
        }) == Some(true)
    } else if content.starts_with(JXL) {
        visit_boxes(content, |kind, body| match (kind, body) {
            // The image has no length of its own, so the decoder must find a loss.
            (b"jxlc", _) | (b"jxlp", Body::Rest(_)) => Some(true),
            (b"jxlp", Body::Known(part)) => {
                Some(part.first().is_some_and(|first| first & JXL_LAST != 0))
            }
            _ => Some(false),
        }) == Some(true)
    } else if content.starts_with(JPEG_2000_STREAM) {
        is_stream_complete(content)
    } else if content.starts_with(b"II*\0") || content.starts_with(b"MM\0*") {
        Tiff::new(content).is_complete()
    } else {
        true
    };
    if is_complete {
        Ending::Complete
    } else {
        Ending::CutOff
    }
}

fn number(content: &[u8], position: usize, length: usize) -> Option<usize> {
    let bytes = content.get(position..position.checked_add(length)?)?;
    let number = bytes
        .iter()
        .fold(0_u64, |number, byte| number << 8 | u64::from(*byte));
    usize::try_from(number).ok()
}

/// The content of a box.
enum Body<'a> {
    Known(&'a [u8]),
    /// The box has no length, so it contains the rest of the file.
    Rest(&'a [u8]),
}

/// Visits the boxes of a file until `visit` finds the end of the image. Returns `None` if
/// a box is not complete, or if `visit` returns `None`.
fn visit_boxes(content: &[u8], visit: impl Fn(&[u8; 4], Body<'_>) -> Option<bool>) -> Option<bool> {
    let mut rest = content;
    while !rest.is_empty() {
        // A box starts with its length and its type. The length 0 means the rest of the
        // file, and the length 1 means that 8 bytes with the length follow the type.
        let kind = rest.get(4..8)?.first_chunk()?;
        let (start, length) = match number(rest, 0, 4)? {
            0 => return visit(kind, Body::Rest(&rest[8..])),
            1 => (16, number(rest, 8, 8)?),
            length => (8, length),
        };
        if visit(kind, Body::Known(rest.get(start..length)?))? {
            return Some(true);
        }
        rest = &rest[length..];
    }
    Some(false)
}

/// Returns whether an image of JPEG 2000 contains all its parts.
fn is_stream_complete(stream: &[u8]) -> bool {
    // The marker at the start has no length.
    let mut position = 2;
    loop {
        match number(stream, position, 2) {
            Some(0xffd9) => return true,
            Some(0xff90) => match number(stream, position + 6, 4) {
                // The part continues until the end of the image.
                Some(0) => return stream.ends_with(&[0xff, 0xd9]),
                Some(length @ 12..) => position = position.saturating_add(length),
                _ => return false,
            },
            Some(0xff00..) => match number(stream, position + 2, 2) {
                Some(length) => position += 2 + length,
                None => return false,
            },
            _ => return false,
        }
    }
}

/// The number of the coefficients in a block of a JPEG.
const COEFFICIENTS: usize = 64;

/// A color channel of a JPEG.
struct Channel {
    id: u8,
    /// The number of the bits that are still missing in each coefficient. A progressive
    /// JPEG adds the bits in several scans.
    missing_bits: [Option<u8>; COEFFICIENTS],
}

fn jpeg(content: &[u8]) -> Ending {
    let mut channels: Vec<Channel> = Vec::new();
    let mut is_progressive = false;
    let mut position = 2;
    loop {
        let Some(marker) = next_marker(content, position) else {
            return Ending::CutOff;
        };
        let kind = content[marker];
        position = marker + 1;
        if kind == 0xd9 {
            return Ending::Complete;
        }
        if matches!(kind, 0x01 | 0xd0..=0xd8) {
            continue;
        }
        let end = number(content, position, 2).map(|length| position + length);
        let Some(segment) = end.and_then(|end| content.get(position + 2..end)) else {
            return Ending::CutOff;
        };
        position += 2 + segment.len();
        match kind {
            0xc4 | 0xc8 | 0xcc => {}
            0xc0..=0xcf => {
                is_progressive = matches!(kind, 0xc2 | 0xc6 | 0xca | 0xce);
                let parts = segment.get(6..).unwrap_or_default().as_chunks::<3>().0;
                channels = parts
                    .iter()
                    .map(|part| Channel {
                        id: part[0],
                        missing_bits: [None; COEFFICIENTS],
                    })
                    .collect();
            }
            0xda => {
                add_scan(&mut channels, segment, is_progressive);
                let start = position;
                match next_marker_after_scan(content, start) {
                    // The next turn reads the marker again.
                    Some(marker) => position = marker,
                    None => {
                        let has_data = content[start..].iter().any(|byte| *byte != 0xff);
                        let is_covered = channels.iter().all(|channel| {
                            let mut bits = channel.missing_bits.iter();
                            bits.all(|bits| *bits == Some(0))
                        });
                        return if has_data && is_covered && !channels.is_empty() {
                            Ending::WithoutMark
                        } else {
                            Ending::CutOff
                        };
                    }
                }
            }
            _ => {}
        }
    }
}

/// Returns the number of the color channels in a JPEG. An image with CMYK colors has 4.
pub fn jpeg_channels(content: &[u8]) -> Option<usize> {
    let mut position = 2;
    while content.starts_with(&[0xff, 0xd8]) {
        let marker = next_marker(content, position)?;
        position = marker + 1;
        match content[marker] {
            0x01 | 0xd0..=0xd8 => {}
            0xd9 | 0xda => return None,
            // The number is after the depth, the height, and the width.
            0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => {
                return number(content, position + 7, 1);
            }
            _ => position += number(content, position, 2)?,
        }
    }
    None
}

/// Returns the position of the byte after `0xff` of the next marker.
fn next_marker(content: &[u8], start: usize) -> Option<usize> {
    let pairs = content.get(start..)?.windows(2);
    let mut markers = pairs.enumerate().filter(|(_, pair)| {
        // Any number of the byte 0xff can be in front of a marker.
        pair[0] == 0xff && !matches!(pair[1], 0x00 | 0xff)
    });
    markers.next().map(|(index, _)| start + index + 1)
}

/// Returns the position of the marker that ends a scan. The marks for a restart are a part
/// of the scan.
fn next_marker_after_scan(content: &[u8], start: usize) -> Option<usize> {
    let mut position = start;
    loop {
        let marker = next_marker(content, position)?;
        if !matches!(content[marker], 0xd0..=0xd7) {
            return Some(marker - 1);
        }
        position = marker + 1;
    }
}

/// Notes the coefficients that a scan contains.
fn add_scan(channels: &mut [Channel], header: &[u8], is_progressive: bool) {
    let Some((count, rest)) = header.split_first() else {
        return;
    };
    let Some((ids, rest)) = rest.split_at_checked(usize::from(*count) * 2) else {
        return;
    };
    let &[first, last, bits, ..] = rest else {
        return;
    };
    let (range, missing) = if is_progressive {
        (usize::from(first)..usize::from(last) + 1, bits & 0x0f)
    } else {
        (0..COEFFICIENTS, 0)
    };
    for id in ids.iter().step_by(2) {
        for channel in channels.iter_mut().filter(|channel| channel.id == *id) {
            if let Some(coefficients) = channel.missing_bits.get_mut(range.clone()) {
                coefficients.fill(Some(missing));
            }
        }
    }
}

/// A TIFF file, or a raw photo with the same structure.
struct Tiff<'a> {
    content: &'a [u8],
    is_little: bool,
}

/// The number of directories that the check reads. A damaged file can have a circle.
const DIRECTORIES_LIMIT: usize = 1_000;
/// The tags with the positions and with the lengths of the parts of an image: strips,
/// tiles, and a JPEG.
const PARTS: [(usize, usize); 3] = [(273, 279), (324, 325), (513, 514)];
/// The tag with the positions of more directories.
const DIRECTORIES: usize = 330;

impl<'a> Tiff<'a> {
    fn new(content: &'a [u8]) -> Self {
        Self {
            content,
            is_little: content.starts_with(b"II"),
        }
    }

    fn number(&self, position: usize, length: usize) -> Option<usize> {
        if !self.is_little {
            return number(self.content, position, length);
        }
        let bytes = self.content.get(position..position.checked_add(length)?)?;
        let bytes = bytes.iter().rev();
        let number = bytes.fold(0_u64, |number, byte| number << 8 | u64::from(*byte));
        usize::try_from(number).ok()
    }

    /// Returns whether the file contains all directories and all parts of the images.
    fn is_complete(&self) -> bool {
        let mut directories: Vec<usize> = self.number(4, 4).into_iter().collect();
        let mut index = 0;
        while let Some(directory) = directories.get(index).copied() {
            if index == DIRECTORIES_LIMIT {
                break;
            }
            index += 1;
            let Some(more) = self.read(directory) else {
                return false;
            };
            for directory in more {
                if directory != 0 && !directories.contains(&directory) {
                    directories.push(directory);
                }
            }
        }
        index > 0
    }

    /// Returns the positions of more directories, or `None` if a part is missing.
    fn read(&self, directory: usize) -> Option<Vec<usize>> {
        let count = self.number(directory, 2)?;
        let entries: Vec<usize> = (0..count).map(|entry| directory + 2 + entry * 12).collect();
        let next = self.number(directory + 2 + count * 12, 4)?;
        let values = |tag| {
            let entry = entries
                .iter()
                .find(|entry| self.number(**entry, 2) == Some(tag));
            entry.map_or(Some(Vec::new()), |entry| self.values(*entry))
        };
        for (positions, lengths) in PARTS {
            for (position, length) in values(positions)?.into_iter().zip(values(lengths)?) {
                if position.checked_add(length)? > self.content.len() {
                    return None;
                }
            }
        }
        let mut more = values(DIRECTORIES)?;
        more.push(next);
        Some(more)
    }

    /// Returns the numbers of an entry. Another type has no numbers.
    fn values(&self, entry: usize) -> Option<Vec<usize>> {
        let size = match self.number(entry + 2, 2)? {
            3 => 2,
            4 | 13 => 4,
            _ => return Some(Vec::new()),
        };
        let count = self.number(entry + 4, 4)?;
        let length = count.checked_mul(size)?;
        // A short value is in the entry itself.
        let start = if length <= 4 {
            entry + 8
        } else {
            self.number(entry + 8, 4)?
        };
        // The check prevents a large list for a wrong number.
        self.content.get(start..start.checked_add(length)?)?;
        (0..count)
            .map(|index| self.number(start + index * size, size))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEIC: &[u8] = include_bytes!("../../kogu_images/testdata/camera.heic");
    const JPEG: &[u8] = include_bytes!("../../kogu_images/testdata/camera.jpg");
    const JP2_FILE: &[u8] = include_bytes!("../../kogu_images/testdata/picture.jp2");

    #[test]
    fn each_box_of_a_photo_must_be_complete() {
        assert_eq!(ending(HEIC), Ending::Complete);
        assert_eq!(ending(&HEIC[..HEIC.len() - 1]), Ending::CutOff);
        let file = |rest: &[u8]| ending(&[b"\0\0\0\x08ftyp", rest].concat());
        for rest in [
            &b""[..],
            b"\0\0\0\0mdat123",
            b"\0\0\0\x01mdat\0\0\0\0\0\0\0\x11a",
        ] {
            assert_eq!(file(rest), Ending::Complete, "{rest:?}");
        }
        for rest in [
            &b"\0\0"[..],
            b"\0\0\0\x01mdat",
            b"\0\0\0\x01mdat\xff\xff\xff\xff\xff\xff\xff\xff",
            b"\0\0\0\x02mdat",
        ] {
            assert_eq!(file(rest), Ending::CutOff, "{rest:?}");
        }
    }

    #[test]
    fn a_jpeg_2000_needs_all_its_parts() {
        let start = JP2_FILE
            .windows(4)
            .position(|part| part == b"jp2c")
            .unwrap();
        let stream = &JP2_FILE[start + 4..];
        // ISO/IEC 15444-1 allows a last box without a length.
        let open = [&JP2_FILE[..start - 4], b"\0\0\0\0jp2c", stream].concat();
        for file in [JP2_FILE, stream, &open] {
            assert_eq!(ending(file), Ending::Complete);
            for length in 13..file.len() {
                assert_eq!(ending(&file[..length]), Ending::CutOff, "{length}");
            }
        }
    }

    #[test]
    fn a_jpeg_xl_needs_its_last_part() {
        // ISO/IEC 18181-2 sets the highest bit in the number of the last part.
        let part = |number: &[u8]| [b"\0\0\0\x0ejxlp", number, b"ab"].concat();
        let (first, last) = (part(b"\0\0\0\0"), part(b"\x80\0\0\x01"));
        let file = [JXL, &first, &last].concat();
        assert_eq!(ending(&file), Ending::Complete);
        for length in JXL.len()..file.len() {
            assert_eq!(ending(&file[..length]), Ending::CutOff, "{length}");
        }
        let one = [JXL, b"\0\0\0\x0ajxlcab"].concat();
        assert_eq!(ending(&one), Ending::Complete);
        assert_eq!(ending(&one[..one.len() - 1]), Ending::CutOff);
    }

    #[test]
    fn only_the_mark_of_a_jpeg_can_be_missing() {
        let length = JPEG.len();
        assert_eq!(ending(JPEG), Ending::Complete);
        // Another image can follow the first one.
        assert_eq!(ending(&[JPEG, b"\0", JPEG].concat()), Ending::Complete);
        assert_eq!(ending(&JPEG[..length - 1]), Ending::WithoutMark);
        assert_eq!(ending(&JPEG[..length - 2]), Ending::WithoutMark);
        let data = JPEG
            .windows(2)
            .rposition(|pair| pair == [0xff, 0xda])
            .unwrap();
        for end in 2..=data + 14 {
            assert_eq!(ending(&JPEG[..end]), Ending::CutOff, "{end}");
        }
    }

    #[test]
    fn a_jpeg_has_a_number_of_channels() {
        assert_eq!(jpeg_channels(JPEG), Some(3));
        assert_eq!(jpeg_channels(&progressive(&[])), Some(1));
        assert_eq!(jpeg_channels(HEIC), None);
        assert_eq!(jpeg_channels(&JPEG[..9]), None);
    }

    /// Returns a progressive JPEG with one channel. Each scan has the first and the last
    /// coefficient, and the number of the missing bits.
    fn progressive(scans: &[(u8, u8, u8)]) -> Vec<u8> {
        let mut file = b"\xff\xd8\xff\xc2\0\x0b\x08\0\x08\0\x08\x01\x01\x11\0".to_vec();
        for (first, last, bits) in scans {
            file.extend([0xff, 0xda, 0, 8, 1, 1, 0, *first, *last, *bits]);
            file.extend(b"ab\xff\0c\xff\xd0d");
        }
        file
    }

    #[test]
    fn a_progressive_jpeg_needs_all_its_scans() {
        let scans = [(0, 0, 1), (1, 63, 0x01), (0, 0, 0x10), (1, 63, 0x10)];
        for count in 1..4 {
            assert_eq!(
                ending(&progressive(&scans[..count])),
                Ending::CutOff,
                "{count}"
            );
        }
        assert_eq!(ending(&progressive(&scans)), Ending::WithoutMark);
        assert_eq!(
            ending(&[&progressive(&scans[..1])[..], b"\xff\xd9"].concat()),
            Ending::Complete
        );
        assert_eq!(
            ending(&progressive(&[(9, 3, 0), (90, 200, 0)])),
            Ending::CutOff
        );
    }

    /// Returns a TIFF with one strip of 8 bytes at its end, in both orders of the bytes.
    fn tiffs() -> [Vec<u8>; 2] {
        // Two entries: the position (273) and the length (279) of the strip.
        let numbers: [(usize, u32); 12] = [
            (2, 42),
            (4, 8),
            (2, 2),
            (2, 273),
            (2, 4),
            (4, 1),
            (4, 38),
            (2, 279),
            (2, 4),
            (4, 1),
            (4, 8),
            (4, 0),
        ];
        [true, false].map(|is_little| {
            let mut file = if is_little { b"II" } else { b"MM" }.to_vec();
            for (length, number) in numbers {
                if is_little {
                    file.extend(&number.to_le_bytes()[..length]);
                } else {
                    file.extend(&number.to_be_bytes()[4 - length..]);
                }
            }
            file.extend([7; 8]);
            file
        })
    }

    #[test]
    fn a_tiff_needs_all_its_strips() {
        for file in tiffs() {
            assert_eq!(ending(&file), Ending::Complete);
            for length in 4..file.len() {
                assert_eq!(ending(&file[..length]), Ending::CutOff, "{length}");
            }
        }
    }

    #[test]
    fn changed_bytes_do_not_stop_the_app() {
        let [little, big] = tiffs();
        for file in [
            HEIC,
            JPEG,
            JP2_FILE,
            &little,
            &big,
            &progressive(&[(0, 0, 1)]),
        ] {
            for position in 0..file.len() {
                let mut changed = file.to_vec();
                for value in [0, 1, 0xff] {
                    changed[position] = value;
                    let _ = ending(&changed);
                }
            }
        }
    }
}
