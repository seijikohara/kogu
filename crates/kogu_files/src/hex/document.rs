//! A file with changes that are not on the disk.

use std::{
    cell::Cell,
    collections::VecDeque,
    fs::{self, File},
    io,
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};

use kogu_tool::{Problem, format};

use super::{
    base::Base,
    content::{Content, Piece},
};
use crate::disk::{self, Stamp};

/// The longest file and the longest content, in bytes.
pub const SIZE_LIMIT: u64 = 1_000_000_000;
/// The highest number of inserted bytes in the content. They stay in the memory.
const MEMORY_LIMIT: u64 = 256_000_000;
/// The highest number of steps that the user can undo.
const STEP_LIMIT: usize = 10_000;
/// The highest number of inserted bytes in the steps.
const STEP_MEMORY_LIMIT: u64 = 128_000_000;

/// A range that differs from the file on the disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// The new bytes in the document. The range is empty after a removal.
    pub range: Range<u64>,
    /// The replaced bytes in the file. The range is empty after an insertion.
    pub original: Range<u64>,
}

/// An edit that the user can undo.
#[derive(Debug)]
struct Step {
    /// The number of the edit. Two steps never have the same number.
    id: u64,
    start: u64,
    removed: Vec<Piece>,
    inserted: Vec<Piece>,
}

impl Step {
    fn memory(&self) -> u64 {
        let pieces = self.removed.iter().chain(&self.inserted);
        pieces.map(Piece::memory_len).sum()
    }
}

/// A file in the hex editor. An edit changes only the memory. [`Document::save`] writes
/// the file.
#[derive(Debug)]
pub struct Document {
    pub(super) content: Content,
    /// The open file. A save replaces it, and the new file gets its information.
    pub(super) file: Arc<File>,
    /// The file with the unchanged bytes.
    pub(super) base: Base,
    /// The state of the file when it had the same bytes as `base`.
    stamp: Cell<Stamp>,
    /// The folder in which the app creates a clone.
    temporary: PathBuf,
    undo: VecDeque<Step>,
    redo: Vec<Step>,
    next_id: u64,
    /// The last step that the file on the disk contains.
    saved: Option<u64>,
}

impl Document {
    /// Opens a file with up to 1 GB. The function reads no content. The document keeps the
    /// present content of the file, also if another program changes the file later. Only a
    /// file on another volume than the temporary files, and a locked file, have no such
    /// protection.
    ///
    /// # Errors
    ///
    /// Returns a problem if the path is not a readable file, if the file is too large,
    /// or if the file is only in iCloud.
    pub fn open(path: &Path) -> Result<Self, Problem> {
        Self::open_with(path, &std::env::temp_dir())
    }

    pub(super) fn open_with(path: &Path, temporary: &Path) -> Result<Self, Problem> {
        let (target, _) = disk::local_file(path)?;
        let (file, metadata) =
            disk::open(&target).map_err(|error| Problem::unreadable(path, &error))?;
        if metadata.len() > SIZE_LIMIT {
            let name = format::file_name(path);
            let limit = format::bytes(SIZE_LIMIT);
            return Err(Problem::new(format!("{name} is larger than {limit}."))
                .hint("Choose a smaller file."));
        }
        let file = Arc::new(file);
        // The state is older than the clone, so a change between both is visible.
        let base = Base::new(&file, &metadata, temporary);
        Ok(Self {
            content: Content::new(target.into(), pieces(&base)),
            file,
            base,
            stamp: Cell::new(Stamp::new(&metadata)),
            temporary: temporary.to_path_buf(),
            undo: VecDeque::new(),
            redo: Vec::new(),
            next_id: 0,
            saved: None,
        })
    }

    /// Returns the file with the bytes of a new file.
    pub(super) fn new_base(&self, file: &Arc<File>) -> io::Result<Base> {
        Ok(Base::new(file, &file.metadata()?, &self.temporary))
    }

    /// Returns the path without symbolic links.
    pub fn path(&self) -> &Path {
        self.content.path()
    }

    /// Returns the present bytes. The call is cheap.
    pub fn content(&self) -> Content {
        self.content.clone()
    }

    /// Returns whether the document differs from the last saved state.
    pub fn is_changed(&self) -> bool {
        self.undo.back().map(|step| step.id) != self.saved
    }

    /// Returns whether another program changed or removed the file after the app opened
    /// it. [`Document::save`] then fails.
    ///
    /// The function compares the complete content if only the information about the file is
    /// new, such as its permissions or its tags. It therefore runs on a background thread.
    pub fn is_outdated(&self) -> bool {
        let states = || {
            // The path can point to another file, and the open file can have a new content.
            let at_path = Stamp::new(&fs::symlink_metadata(self.path()).ok()?);
            let open = Stamp::new(&self.file.metadata().ok()?);
            (at_path == open).then_some(open)
        };
        let Some(present) = states() else {
            return true;
        };
        if present == self.stamp.get() {
            return false;
        }
        let is_equal = self.base.is_clone
            && present.has_same_time(&self.stamp.get())
            && self.base.is_equal(&self.file).unwrap_or(false)
            // The file can change during the comparison.
            && states() == Some(present);
        if is_equal {
            self.stamp.set(present);
        }
        !is_equal
    }

    /// Returns whether the app can still read the bytes from the start of the document.
    pub(super) fn has_old_content(&self) -> bool {
        if self.base.is_clone {
            return true;
        }
        let Ok(open) = self.file.metadata().map(|metadata| Stamp::new(&metadata)) else {
            return false;
        };
        let at_path = fs::symlink_metadata(self.path());
        let is_at_path = at_path.is_ok_and(|metadata| Stamp::new(&metadata).is_same_file(&open));
        // A removed, moved, or replaced file has new information, but its old content.
        open == self.stamp.get() || !is_at_path && open.has_same_time(&self.stamp.get())
    }

    /// Returns the ranges that differ from the file on the disk, in the order of the
    /// document.
    pub fn changes(&self) -> Vec<Change> {
        let mut changes = Vec::new();
        let (mut position, mut original, mut start) = (0, 0, 0);
        let mut add = |range: Range<u64>, original: Range<u64>| {
            if !range.is_empty() || !original.is_empty() {
                changes.push(Change { range, original });
            }
        };
        for piece in self.content.pieces() {
            // An edit never moves bytes, so the pieces of the file have a rising position.
            if let Some(place) = piece.position_in(&self.base.file) {
                add(start..position, original..place);
                original = place + piece.len();
                start = position + piece.len();
            }
            position += piece.len();
        }
        add(start..position, original..self.base.length);
        changes
    }

    /// Replaces the bytes from `start`, and returns the range of the new bytes. New bytes
    /// after the end make the document longer. A document with the same bytes gets no
    /// step.
    ///
    /// # Errors
    ///
    /// Returns a problem if `start` is after the end, or if the document gets too large.
    pub fn overwrite(&mut self, start: u64, bytes: &[u8]) -> Result<Range<u64>, Problem> {
        self.check_position(start)?;
        let new = start..start + bytes.len() as u64;
        let old = start..new.end.min(self.content.len());
        if self.content.read(old.clone())? != bytes {
            self.edit(old, bytes)?;
        }
        Ok(new)
    }

    /// Inserts bytes before the byte at `start`, and returns their range.
    ///
    /// # Errors
    ///
    /// Returns a problem if `start` is after the end, or if the document gets too large.
    pub fn insert(&mut self, start: u64, bytes: &[u8]) -> Result<Range<u64>, Problem> {
        self.check_position(start)?;
        if !bytes.is_empty() {
            self.edit(start..start, bytes)?;
        }
        Ok(start..start + bytes.len() as u64)
    }

    /// Removes bytes, and returns the empty range at their place.
    ///
    /// # Errors
    ///
    /// Returns a problem if the range is not in the document.
    pub fn remove(&mut self, range: Range<u64>) -> Result<Range<u64>, Problem> {
        self.check_position(range.start.max(range.end))?;
        let place = range.start..range.start;
        if !range.is_empty() {
            self.edit(range, &[])?;
        }
        Ok(place)
    }

    /// Returns whether [`Document::undo`] has an effect.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Returns whether [`Document::redo`] has an effect.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Removes the last edit, and returns the range of the restored bytes.
    pub fn undo(&mut self) -> Option<Range<u64>> {
        let step = self.undo.pop_back()?;
        let range = replace(&mut self.content, step.start, &step.inserted, &step.removed);
        self.redo.push(step);
        Some(range)
    }

    /// Repeats the last removed edit, and returns the range of its bytes.
    pub fn redo(&mut self) -> Option<Range<u64>> {
        let step = self.redo.pop()?;
        let range = replace(&mut self.content, step.start, &step.removed, &step.inserted);
        self.undo.push_back(step);
        Some(range)
    }

    fn check_position(&self, position: u64) -> Result<(), Problem> {
        if position > self.content.len() {
            return Err(Problem::new(format!(
                "The position {} is after the end of the document.",
                format::number(position)
            )));
        }
        Ok(())
    }

    fn edit(&mut self, range: Range<u64>, bytes: &[u8]) -> Result<(), Problem> {
        let added = bytes.len() as u64;
        if self.content.len() - (range.end - range.start) + added > SIZE_LIMIT {
            let limit = format::bytes(SIZE_LIMIT);
            return Err(Problem::new(format!(
                "The document would become larger than {limit}."
            )));
        }
        let pieces = self.content.pieces().iter().map(Piece::memory_len);
        if pieces.sum::<u64>() + added > MEMORY_LIMIT {
            let limit = format::bytes(MEMORY_LIMIT);
            return Err(
                Problem::new(format!("The changes contain more than {limit}."))
                    .hint("Save the document first."),
            );
        }
        let inserted = if bytes.is_empty() {
            Vec::new()
        } else {
            vec![Piece::memory(bytes)]
        };
        let start = range.start;
        let removed = self.content.replace(range, inserted.clone());
        self.next_id += 1;
        self.redo.clear();
        self.undo.push_back(Step {
            id: self.next_id,
            start,
            removed,
            inserted,
        });
        self.forget_old_steps();
        Ok(())
    }

    /// Removes the oldest steps above the limits. The last step always stays.
    fn forget_old_steps(&mut self) {
        let mut memory: u64 = self.undo.iter().map(Step::memory).sum();
        while self.undo.len() > 1 && (self.undo.len() > STEP_LIMIT || memory > STEP_MEMORY_LIMIT) {
            if let Some(step) = self.undo.pop_front() {
                memory -= step.memory();
                if self.saved.is_none() {
                    // The document cannot return to the state of the file any more.
                    self.saved = Some(0);
                }
            }
        }
    }

    /// Continues with a new file that contains the present bytes. The steps stay.
    pub(super) fn continue_with(
        &mut self,
        path: Arc<Path>,
        file: Arc<File>,
        base: Base,
        stamp: Stamp,
    ) {
        self.content = Content::new(path, pieces(&base));
        self.file = file;
        self.base = base;
        self.stamp.set(stamp);
        self.saved = self.undo.back().map(|step| step.id);
    }
}

/// Returns the pieces of an unchanged file.
fn pieces(base: &Base) -> Vec<Piece> {
    if base.length == 0 {
        Vec::new()
    } else {
        vec![Piece::file(Arc::clone(&base.file), base.length)]
    }
}

/// Replaces the bytes of the pieces `old` at `start` with the pieces `new`.
fn replace(content: &mut Content, start: u64, old: &[Piece], new: &[Piece]) -> Range<u64> {
    let length = |pieces: &[Piece]| pieces.iter().map(Piece::len).sum::<u64>();
    content.replace(start..start + length(old), new.to_vec());
    start..start + length(new)
}
