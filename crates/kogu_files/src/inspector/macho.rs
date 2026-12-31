//! Programs and libraries for macOS.
//!
//! The headers `mach-o/loader.h`, `mach-o/fat.h`, and `mach/machine.h` of the macOS SDK
//! define the numbers.

use std::{fs::File, io, os::unix::fs::FileExt as _};

/// The number at the start of a file with several architectures.
const FAT: u32 = 0xCAFE_BABE;
/// The size of the description of one architecture, in bytes.
const FAT_ENTRY: u64 = 20;
/// The highest number of architectures. A real file has fewer than ten.
const MOST_ENTRIES: u32 = 32;
/// The part of the subtype that names a variant of the processor.
const SUBTYPE: u32 = 0x00FF_FFFF;

/// The details of a program or of a library.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    /// The processors that can run the file.
    pub processors: Vec<&'static str>,
    /// What the file is, such as `Program`.
    pub content: &'static str,
}

/// Reads the headers of a Mach-O file. A damaged file has no details.
pub fn read(file: &File) -> Option<Program> {
    if word(file, 0).ok()?.0 != FAT {
        let (processor, content) = header(file, 0)?;
        return Some(Program {
            processors: vec![processor],
            content,
        });
    }
    let count = word(file, 4).ok()?.0;
    if count == 0 || count > MOST_ENTRIES {
        return None;
    }
    let headers = (0..u64::from(count)).map(|index| {
        let start = word(file, 8 + index * FAT_ENTRY + 8).ok()?.0;
        header(file, u64::from(start))
    });
    let headers: Vec<_> = headers.collect::<Option<_>>()?;
    Some(Program {
        content: headers.first()?.1,
        processors: headers
            .into_iter()
            .map(|(processor, _)| processor)
            .collect(),
    })
}

/// Returns the number at a position in both byte orders. The highest byte is first in
/// the first one.
fn word(file: &File, position: u64) -> io::Result<(u32, u32)> {
    let mut bytes = [0; 4];
    file.read_exact_at(&mut bytes, position)?;
    Ok((u32::from_be_bytes(bytes), u32::from_le_bytes(bytes)))
}

/// Returns the processor and the content of the part at a position.
fn header(file: &File, start: u64) -> Option<(&'static str, &'static str)> {
    let is_little = match word(file, start).ok()?.0 {
        0xFEED_FACE | 0xFEED_FACF => false,
        0xCEFA_EDFE | 0xCFFA_EDFE => true,
        _ => return None,
    };
    let number = |offset| {
        let (big, little) = word(file, start + offset).ok()?;
        Some(if is_little { little } else { big })
    };
    let processor = match (number(4)?, number(8)? & SUBTYPE) {
        (0x0100_000C, 2) => "Apple silicon (arm64e)",
        (0x0100_000C, _) => "Apple silicon (arm64)",
        (0x0200_000C, _) => "Apple Watch (arm64_32)",
        (0x0100_0007, 8) => "Intel (x86_64h)",
        (0x0100_0007, _) => "Intel (x86_64)",
        (7, _) => "Intel (i386)",
        (12, _) => "ARM (32 bits)",
        (18, _) => "PowerPC (ppc)",
        (0x0100_0012, _) => "PowerPC (ppc64)",
        _ => "Unknown processor",
    };
    let content = match number(12)? {
        1 => "Object file",
        2 => "Program",
        4 => "Memory of a crashed program",
        6 => "Dynamic library",
        7 => "Dynamic linker",
        8 => "Plug-in",
        9 => "Stub of a dynamic library",
        10 => "Debug information",
        11 => "Kernel extension",
        _ => "Unknown content",
    };
    Some((processor, content))
}
