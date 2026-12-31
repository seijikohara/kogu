//! The bytes of a document.
//!
//! A document is a list of pieces. A piece is a part of a file or of inserted bytes, so
//! an edit copies no bytes, and a file with 1 GB uses little memory.

use std::{fs::File, io, ops::Range, os::unix::fs::FileExt as _, path::Path, sync::Arc};

use kogu_tool::{Problem, format};

/// The origin of a piece.
#[derive(Clone, Debug)]
enum Source {
    /// An open file. The bytes stay available after another file takes its place.
    File(Arc<File>),
    /// Inserted bytes.
    Memory(Arc<[u8]>),
}

/// A part of a file or of inserted bytes.
#[derive(Clone, Debug)]
pub(super) struct Piece {
    source: Source,
    start: u64,
    length: u64,
}

impl Piece {
    /// Creates a piece with all bytes of a file.
    pub(super) fn file(file: Arc<File>, length: u64) -> Self {
        Self {
            source: Source::File(file),
            start: 0,
            length,
        }
    }

    /// Creates a piece with a copy of the bytes.
    pub(super) fn memory(bytes: &[u8]) -> Self {
        Self {
            source: Source::Memory(bytes.into()),
            start: 0,
            length: bytes.len() as u64,
        }
    }

    /// Returns the number of bytes.
    pub(super) fn len(&self) -> u64 {
        self.length
    }

    /// Returns the number of bytes in the memory.
    pub(super) fn memory_len(&self) -> u64 {
        match self.source {
            Source::File(_) => 0,
            Source::Memory(_) => self.length,
        }
    }

    /// Returns the position of the piece in a file, or `None` if the bytes have another
    /// origin.
    pub(super) fn position_in(&self, file: &Arc<File>) -> Option<u64> {
        match &self.source {
            Source::File(source) if Arc::ptr_eq(source, file) => Some(self.start),
            _ => None,
        }
    }

    /// Returns a part of the piece.
    fn part(&self, range: Range<u64>) -> Self {
        Self {
            source: self.source.clone(),
            start: self.start + range.start,
            length: range.end - range.start,
        }
    }

    /// Fills the buffer with the bytes from `offset`. The piece contains all of them.
    pub(super) fn read(&self, offset: u64, buffer: &mut [u8]) -> io::Result<()> {
        let start = self.start + offset;
        match &self.source {
            Source::File(file) => file.read_exact_at(buffer, start),
            Source::Memory(bytes) => {
                let start = usize::try_from(start).map_err(io::Error::other)?;
                let bytes = bytes.get(start..start + buffer.len());
                let bytes = bytes.ok_or(io::ErrorKind::UnexpectedEof)?;
                buffer.copy_from_slice(bytes);
                Ok(())
            }
        }
    }
}

/// Creates a problem for a file that the app opened earlier. The file is shorter now if
/// a read reaches its end.
pub(super) fn unreadable(path: &Path, error: &io::Error) -> Problem {
    if error.kind() == io::ErrorKind::UnexpectedEof {
        let name = format::file_name(path);
        Problem::new(format!("Another program changed {name}.")).hint("Open the file again.")
    } else {
        Problem::unreadable(path, error)
    }
}

/// The bytes of a [`super::Document`] at one moment. A copy is cheap, and a later edit
/// does not change it, so a background thread can read it.
#[derive(Clone, Debug)]
pub struct Content {
    path: Arc<Path>,
    pieces: Vec<Piece>,
    length: u64,
}

impl Content {
    pub(super) fn new(path: Arc<Path>, pieces: Vec<Piece>) -> Self {
        let length = pieces.iter().map(Piece::len).sum();
        Self {
            path,
            pieces,
            length,
        }
    }

    /// Returns the number of bytes.
    pub fn len(&self) -> u64 {
        self.length
    }

    /// Returns whether the content has no bytes.
    pub fn is_empty(&self) -> bool {
        self.length == 0
    }

    /// Returns the bytes in a range. The result is shorter if the range is longer than
    /// the content.
    ///
    /// # Errors
    ///
    /// Returns a problem if the file is not readable any more.
    pub fn read(&self, range: Range<u64>) -> Result<Vec<u8>, Problem> {
        let end = range.end.min(self.length);
        let length = usize::try_from(end.saturating_sub(range.start)).unwrap_or(usize::MAX);
        let mut bytes = vec![0; length];
        let mut rest = bytes.as_mut_slice();
        let mut start = 0;
        for piece in &self.pieces {
            if rest.is_empty() {
                break;
            }
            let piece_end = start + piece.length;
            if piece_end > range.start {
                let offset = range.start.saturating_sub(start);
                let available = usize::try_from(piece.length - offset).unwrap_or(usize::MAX);
                let (part, next) = rest.split_at_mut(available.min(rest.len()));
                piece
                    .read(offset, part)
                    .map_err(|error| unreadable(&self.path, &error))?;
                rest = next;
            }
            start = piece_end;
        }
        Ok(bytes)
    }

    pub(super) fn path(&self) -> &Arc<Path> {
        &self.path
    }

    pub(super) fn pieces(&self) -> &[Piece] {
        &self.pieces
    }

    /// Replaces a range, and returns the earlier pieces.
    pub(super) fn replace(&mut self, range: Range<u64>, pieces: Vec<Piece>) -> Vec<Piece> {
        let first = self.split(range.start);
        let last = self.split(range.end);
        self.length -= range.end - range.start;
        self.length += pieces.iter().map(Piece::len).sum::<u64>();
        self.pieces.splice(first..last, pieces).collect()
    }

    /// Divides the piece at a position, and returns the index of the piece that starts
    /// there.
    fn split(&mut self, position: u64) -> usize {
        let mut start = 0;
        for index in 0..self.pieces.len() {
            if position == start {
                return index;
            }
            let length = self.pieces[index].length;
            if position < start + length {
                let right = self.pieces[index].part(position - start..length);
                self.pieces[index].length = position - start;
                self.pieces.insert(index + 1, right);
                return index + 1;
            }
            start += length;
        }
        self.pieces.len()
    }
}
