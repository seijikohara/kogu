//! The patch that changes the first text into the second text.

use std::fmt::Write as _;

use kogu_tool::DiffRow;

use super::lines::{End, Line, Options};
use crate::outcome::BYTE_ORDER_MARK;

/// The number of equal lines around a change, as in `diff -u` and `git diff`.
const CONTEXT: usize = 3;

/// The meaning of a line in a patch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sign {
    Context,
    Removed,
    Added,
}

/// A line of a patch.
#[derive(Clone, Copy)]
struct Entry<'a> {
    sign: Sign,
    line: Line<'a>,
    /// Whether a byte order mark is before the line.
    has_mark: bool,
}

impl<'a> Entry<'a> {
    fn new(sign: Sign, line: Line<'a>) -> Self {
        Self {
            sign,
            line,
            has_mark: false,
        }
    }
}

impl Entry<'_> {
    fn is_old(&self) -> bool {
        self.sign != Sign::Added
    }

    fn is_new(&self) -> bool {
        self.sign != Sign::Removed
    }
}

/// Returns the patch in the unified format, or an empty text without a change.
///
/// `git apply` and `patch` accept the result. A difference that the comparison ignores is
/// no change, so the lines of the first text stay. The value `marks` tells which text has
/// a byte order mark before its first line.
pub fn unified(
    rows: &[DiffRow],
    left: &[Line<'_>],
    right: &[Line<'_>],
    options: Options,
    marks: (bool, bool),
    file_name: &str,
) -> String {
    let mut entries = Vec::with_capacity(rows.len());
    let mut added = Vec::new();
    for row in rows {
        let old = row.left.as_ref().map(|line| left[line.number - 1]);
        let new = row.right.as_ref().map(|line| right[line.number - 1]);
        let is_context = match (old, new) {
            (Some(old), Some(new)) => {
                row.is_equal && (old.end == new.end || options.ignores_spaces)
            }
            _ => row.is_equal,
        };
        if is_context {
            entries.append(&mut added);
            entries.extend(old.map(|line| Entry::new(Sign::Context, line)));
        } else {
            entries.extend(old.map(|line| Entry::new(Sign::Removed, line)));
            added.extend(new.map(|line| Entry::new(Sign::Added, line)));
        }
    }
    entries.append(&mut added);
    finish_lines(&mut entries);
    add_marks(&mut entries, marks);
    write(&entries, file_name)
}

/// Adds the missing line ends before other lines. Without a line end, a line must be the
/// last one of its text.
fn finish_lines(entries: &mut Vec<Entry<'_>>) {
    let Some(last_new) = entries.iter().rposition(Entry::is_new) else {
        return;
    };
    let mut index = 0;
    let mut last_new = last_new;
    while index < last_new {
        let entry = entries[index];
        if entry.line.end == End::None && entry.is_new() {
            let line = Line {
                end: End::Lf,
                ..entry.line
            };
            let added = Entry::new(Sign::Added, line);
            if entry.sign == Sign::Context {
                entries[index].sign = Sign::Removed;
                entries.insert(index + 1, added);
                last_new += 1;
                index += 1;
            } else {
                entries[index] = added;
            }
        }
        index += 1;
    }
}

/// Puts the byte order mark before the first line of each text with a mark. A context line
/// is in both texts, so it becomes a change if only one of the texts has the mark there.
fn add_marks(entries: &mut Vec<Entry<'_>>, (old_mark, new_mark): (bool, bool)) {
    // A file with only a mark has one line without a line end.
    const EMPTY: Line<'_> = Line {
        text: "",
        end: End::None,
    };
    if old_mark && !entries.iter().any(Entry::is_old) {
        entries.insert(0, Entry::new(Sign::Removed, EMPTY));
    }
    if new_mark && !entries.iter().any(Entry::is_new) {
        entries.push(Entry::new(Sign::Added, EMPTY));
    }
    let old = entries.iter().position(Entry::is_old);
    let new = entries.iter().position(Entry::is_new);
    // The larger index is the last one, so a new entry moves no other first line.
    for index in [old.min(new), old.max(new)].into_iter().flatten() {
        let has_old = old_mark && old == Some(index);
        let has_new = new_mark && new == Some(index);
        let entry = entries[index];
        if entry.sign != Sign::Context || has_old == has_new {
            entries[index].has_mark = has_old || has_new;
            continue;
        }
        entries[index] = Entry {
            sign: Sign::Added,
            has_mark: has_new,
            ..entry
        };
        let removed = Entry {
            sign: Sign::Removed,
            has_mark: has_old,
            ..entry
        };
        // The removed lines are before the added lines.
        let place = if old == Some(index) { 0 } else { index };
        entries.insert(place, removed);
        break;
    }
}

fn write(entries: &[Entry<'_>], file_name: &str) -> String {
    let changes: Vec<_> = (0..entries.len())
        .filter(|index| entries[*index].sign != Sign::Context)
        .collect();
    if changes.is_empty() {
        return String::new();
    }
    // `patch` reads the name up to a tab, so a name can contain spaces.
    let mark = if file_name.contains(' ') { "\t" } else { "" };
    let mut patch = format!("--- a/{file_name}{mark}\n+++ b/{file_name}{mark}\n");
    let (mut next, mut old_line, mut new_line) = (0, 1, 1);
    for block in changes.chunk_by(|first, second| second - first <= 2 * CONTEXT + 1) {
        let ([first, ..], [.., last]) = (block, block) else {
            continue;
        };
        let start = first.saturating_sub(CONTEXT);
        let end = (last + 1 + CONTEXT).min(entries.len());
        let count = |entries: &[Entry<'_>]| {
            let old = entries.iter().filter(|entry| entry.is_old()).count();
            let new = entries.iter().filter(|entry| entry.is_new()).count();
            (old, new)
        };
        let skipped = count(&entries[next..start]);
        let (old, new) = count(&entries[start..end]);
        old_line += skipped.0;
        new_line += skipped.1;
        // An empty side has the number of the line before it.
        let old_start = if old == 0 { old_line - 1 } else { old_line };
        let new_start = if new == 0 { new_line - 1 } else { new_line };
        let _ = writeln!(patch, "@@ -{old_start},{old} +{new_start},{new} @@");
        for entry in &entries[start..end] {
            patch.push(match entry.sign {
                Sign::Context => ' ',
                Sign::Removed => '-',
                Sign::Added => '+',
            });
            if entry.has_mark {
                patch.push(BYTE_ORDER_MARK);
            }
            patch.push_str(entry.line.text);
            patch.push_str(match entry.line.end {
                End::Lf => "\n",
                End::CrLf => "\r\n",
                End::None => "\n\\ No newline at end of file\n",
            });
        }
        old_line += old;
        new_line += new;
        next = end;
    }
    patch
}
