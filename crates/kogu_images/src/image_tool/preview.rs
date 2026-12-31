//! The small preview image in Exif data.

/// The position of the number with the start of the first directory.
const FIRST: usize = 4;
/// The bytes of an entry in a directory.
const ENTRY: usize = 12;
/// The bytes of a value for each type, from the type 1 to the type 12.
const TYPE_BYTES: [usize; 12] = [1, 1, 2, 4, 8, 1, 1, 2, 4, 8, 4, 8];
/// The tags with the positions and with the lengths of the pixels: strips, and a JPEG.
const PIXELS: [(usize, usize); 2] = [(273, 279), (513, 514)];

/// Removes the second directory with its values and its pixels. The other bytes keep their
/// place, because a camera also stores positions that nobody else knows. Returns `None` if
/// the structure is damaged.
pub fn remove(data: &mut Vec<u8>) -> Option<()> {
    let reader = Reader {
        is_little: data.starts_with(b"II"),
        data: data.as_slice(),
    };
    let first = reader.number(FIRST, 4)?;
    let link = first + 2 + reader.number(first, 2)? * ENTRY;
    let second = reader.number(link, 4)?;
    if second == 0 {
        return Some(());
    }
    let mut ranges = reader.ranges(second)?;
    ranges.push((link, 4));
    for (start, length) in &ranges {
        data.get_mut(*start..start.checked_add(*length)?)?.fill(0);
    }
    // The preview is usually at the end, and zeros would make the new file larger.
    ranges.sort_unstable();
    for (start, length) in ranges.into_iter().rev() {
        if start > link && start + length == data.len() {
            data.truncate(start);
        }
    }
    Some(())
}

struct Reader<'a> {
    is_little: bool,
    data: &'a [u8],
}

impl Reader<'_> {
    fn number(&self, position: usize, length: usize) -> Option<usize> {
        let bytes = self.data.get(position..position.checked_add(length)?)?;
        let add = |number: usize, byte: &u8| number << 8 | usize::from(*byte);
        Some(if self.is_little {
            bytes.iter().rev().fold(0, add)
        } else {
            bytes.iter().fold(0, add)
        })
    }

    /// Returns the starts and the lengths of the parts of a directory.
    fn ranges(&self, directory: usize) -> Option<Vec<(usize, usize)>> {
        let count = self.number(directory, 2)?;
        let mut ranges = vec![(directory, 2 + count * ENTRY + 4)];
        let entries = (0..count).map(|index| directory + 2 + index * ENTRY);
        let mut values = Vec::new();
        for entry in entries {
            let kind = self.number(entry + 2, 2)?;
            let size = kind.checked_sub(1).and_then(|kind| TYPE_BYTES.get(kind))?;
            let count = self.number(entry + 4, 4)?;
            let length = count.checked_mul(*size)?;
            // A short value is in the entry itself.
            let start = if length <= 4 {
                entry + 8
            } else {
                let start = self.number(entry + 8, 4)?;
                ranges.push((start, length));
                start
            };
            self.data.get(start..start.checked_add(length)?)?;
            values.push((self.number(entry, 2)?, start, *size, count));
        }
        let numbers = |tag| {
            let value = values.iter().find(|(known, ..)| *known == tag);
            value.map_or(Some(Vec::new()), |(_, start, size, count)| {
                let positions = (0..*count).map(|index| start + index * size);
                positions
                    .map(|position| self.number(position, (*size).min(4)))
                    .collect()
            })
        };
        for (starts, lengths) in PIXELS {
            ranges.extend(numbers(starts)?.into_iter().zip(numbers(lengths)?));
        }
        Some(ranges)
    }
}
