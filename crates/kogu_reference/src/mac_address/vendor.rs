//! The vendors of network interfaces.
//!
//! `script/vendor-table` builds the table and describes its layout.

use std::cmp::Ordering;

use super::mac::Mac;

static TABLE: &[u8] = include_bytes!("../../data/vendors.bin");

/// The length of the mark at the start of the table.
const MAGIC_LENGTH: usize = 4;
/// The number of counts after the mark.
const COUNTS: usize = 4;
const HEADER_LENGTH: usize = MAGIC_LENGTH + COUNTS * size_of::<u32>();
const NAME_INDEX_LENGTH: usize = size_of::<u16>();
/// The number of bytes that store the prefixes of each registry.
const PREFIX_LENGTHS: [usize; 3] = [3, 4, 5];
/// The bits of the last byte that belong to the prefixes of each registry.
const LAST_BYTE_MASKS: [u8; 3] = [0xff, 0xf0, 0xf0];

/// Returns the name of the company that the IEEE assigned the address to.
///
/// Returns `None` for a private address, because its digits are random.
pub fn vendor(address: Mac) -> Option<&'static str> {
    if address.is_private() || address.is_group() {
        return None;
    }
    // A longer prefix is part of a shorter prefix, so the longest match wins.
    (0..PREFIX_LENGTHS.len())
        .rev()
        .find_map(|group| find(group, address.0))
        .and_then(name)
}

fn count(index: usize) -> usize {
    read_u32(MAGIC_LENGTH + index * size_of::<u32>())
}

fn read_u32(offset: usize) -> usize {
    TABLE[offset..offset + size_of::<u32>()]
        .iter()
        .fold(0, |value, byte| value << 8 | usize::from(*byte))
}

fn group_start(group: usize) -> usize {
    HEADER_LENGTH
        + (0..group)
            .map(|group| count(group) * (PREFIX_LENGTHS[group] + NAME_INDEX_LENGTH))
            .sum::<usize>()
}

/// Returns the index of the name for the prefix of `octets`.
fn find(group: usize, octets: [u8; 6]) -> Option<usize> {
    let length = PREFIX_LENGTHS[group];
    let mut prefix = octets;
    prefix[length - 1] &= LAST_BYTE_MASKS[group];
    let prefix = &prefix[..length];

    let start = group_start(group);
    let entry_length = length + NAME_INDEX_LENGTH;
    let (mut low, mut high) = (0, count(group));
    while low < high {
        let middle = low.midpoint(high);
        let entry = &TABLE[start + middle * entry_length..][..entry_length];
        match entry[..length].cmp(prefix) {
            Ordering::Less => low = middle + 1,
            Ordering::Greater => high = middle,
            Ordering::Equal => {
                return Some(usize::from(entry[length]) << 8 | usize::from(entry[length + 1]));
            }
        }
    }
    None
}

fn name(index: usize) -> Option<&'static str> {
    let ends = group_start(PREFIX_LENGTHS.len());
    let names = ends + count(PREFIX_LENGTHS.len()) * size_of::<u32>();
    let end = |index: usize| read_u32(ends + index * size_of::<u32>());
    let start = if index == 0 { 0 } else { end(index - 1) };
    std::str::from_utf8(&TABLE[names + start..names + end(index)]).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_vendors_in_all_registries() {
        // The first and the last octets do not matter for the shorter prefixes.
        assert_eq!(vendor(Mac([0x00, 0x03, 0x93, 0, 0, 1])), Some("Apple"));
        assert_eq!(
            vendor(Mac([0xc8, 0x5c, 0xe2, 0x7f, 0xff, 0xff])),
            Some("Synergy Systems And Solutions")
        );
        assert_eq!(
            vendor(Mac([0x8c, 0x1f, 0x64, 0x9b, 0x9f, 0xff])),
            Some("Quercus Technologies")
        );
    }

    #[test]
    fn reads_every_entry() {
        assert_eq!(&TABLE[..MAGIC_LENGTH], b"VND1");
        for (group, length) in PREFIX_LENGTHS.into_iter().enumerate() {
            let start = group_start(group);
            let mut previous = Vec::new();
            for entry in TABLE[start..]
                .chunks_exact(length + NAME_INDEX_LENGTH)
                .take(count(group))
            {
                assert!(previous.as_slice() < &entry[..length]);
                previous = entry[..length].to_vec();
                let mut octets = [0; 6];
                octets[..length].copy_from_slice(&entry[..length]);
                let index = find(group, octets).unwrap();
                assert!(!name(index).unwrap().is_empty());
            }
        }
    }

    #[test]
    fn does_not_guess_the_vendor_of_a_private_address() {
        assert_eq!(vendor(Mac([0x02, 0x03, 0x93, 0, 0, 1])), None);
        assert_eq!(vendor(Mac([0xff; 6])), None);
    }
}
