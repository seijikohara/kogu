//! The rows on the screen. A row of the comparison can need several rows, and equal rows
//! can be behind one row.

use std::{collections::HashSet, ops::Range};

use kogu_tool::{Diff, DiffRow};

use super::line::{Line, columns};

/// The number of equal rows that stay next to a change.
const CONTEXT: usize = 3;
/// The least number of hidden rows. The row that hides them needs the place of one row.
const LEAST_HIDDEN: usize = 2;

/// A row on the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// A part of a row of the comparison.
    Row { row: usize, part: usize },
    /// Hidden equal rows.
    Fold(Range<usize>),
}

/// The numbers of columns of a row on both sides.
type Widths = [usize; 2];

/// The facts about a comparison that do not depend on the window.
pub struct Content {
    widths: Vec<Widths>,
    /// The rows of each change. A change contains the changed rows without an equal row
    /// between them.
    pub changes: Vec<Range<usize>>,
    /// The greatest number of columns.
    pub width: usize,
    /// The greatest number of a line.
    pub last_number: usize,
}

impl Content {
    pub fn new(diff: &Diff) -> Self {
        let sides = |row: &DiffRow| [&row.left, &row.right].map(Option::is_some);
        debug_assert!(diff.rows.iter().all(|row| sides(row) != [false, false]));
        let widths = diff.rows.iter().map(|row| {
            [&row.left, &row.right].map(|line| line.as_ref().map_or(0, |line| columns(&line.text)))
        });
        let widths: Vec<Widths> = widths.collect();
        let mut changes: Vec<Range<usize>> = Vec::new();
        for (index, row) in diff.rows.iter().enumerate() {
            if row.is_equal {
                continue;
            }
            match changes.last_mut() {
                Some(change) if change.end == index => change.end += 1,
                _ => changes.push(index..index + 1),
            }
        }
        let numbers = diff.rows.iter().flat_map(|row| [&row.left, &row.right]);
        Self {
            width: widths.iter().flatten().copied().max().unwrap_or_default(),
            widths,
            changes,
            last_number: numbers
                .flatten()
                .map(|line| line.number)
                .max()
                .unwrap_or_default(),
        }
    }

    /// Creates the rows on the screen.
    ///
    /// Without `wrap`, each row has one part. `opened` contains the starts of the hidden
    /// rows that the user opened.
    pub fn places(
        &self,
        diff: &Diff,
        wrap: Option<usize>,
        only_changes: bool,
        opened: &HashSet<usize>,
    ) -> Vec<Place> {
        let mut places = Vec::with_capacity(diff.rows.len());
        let show = |rows: Range<usize>, places: &mut Vec<Place>| {
            for row in rows {
                let parts = wrap.map_or(1, |wrap| self.parts(&diff.rows[row], row, wrap));
                places.extend((0..parts).map(|part| Place::Row { row, part }));
            }
        };
        if !only_changes {
            show(0..diff.rows.len(), &mut places);
            return places;
        }
        let mut position = 0;
        let end = diff.rows.len()..diff.rows.len();
        for change in self.changes.iter().chain([&end]) {
            let before = if position == 0 { 0 } else { CONTEXT };
            let after = if change.is_empty() { 0 } else { CONTEXT };
            let hidden = position + before..change.start.saturating_sub(after);
            if hidden.len() >= LEAST_HIDDEN && !opened.contains(&hidden.start) {
                show(position..hidden.start, &mut places);
                let end = hidden.end;
                places.push(Place::Fold(hidden));
                show(end..change.end, &mut places);
            } else {
                show(position..change.end, &mut places);
            }
            position = change.end;
        }
        places
    }

    /// Returns the number of parts of a row.
    fn parts(&self, row: &DiffRow, index: usize, wrap: usize) -> usize {
        let count = |line: &Option<kogu_tool::DiffLine>, width: usize| match line {
            Some(line) if width > wrap => Line::new(&line.text).parts(wrap).len(),
            _ => 1,
        };
        let [left, right] = self.widths[index];
        count(&row.left, left).max(count(&row.right, right))
    }

    /// Returns the number of the change with a row.
    pub fn change_at(&self, row: usize) -> Option<usize> {
        let index = self.changes.partition_point(|change| change.end <= row);
        self.changes.get(index)?.contains(&row).then_some(index)
    }
}

/// Returns the first place with a row at or after `row`.
pub fn place_of(places: &[Place], row: usize) -> usize {
    places.partition_point(|place| match place {
        Place::Row { row: other, .. } => *other < row,
        Place::Fold(rows) => rows.end <= row,
    })
}

#[cfg(test)]
mod tests {
    use kogu_tool::DiffLine;

    use super::*;

    /// Creates a comparison. `=` is an equal row, `-` and `+` are rows with one side, and
    /// `~` is a changed row. `b` is a blank line that the comparison ignored.
    fn diff(rows: &str) -> Diff {
        let line = |number| {
            Some(DiffLine {
                number,
                text: "abcdef".to_owned(),
                changes: Vec::new(),
            })
        };
        let rows = rows.chars().enumerate().map(|(index, kind)| DiffRow {
            left: (kind != '+').then(|| line(index + 1)).flatten(),
            right: (kind != '-' && kind != 'b')
                .then(|| line(index + 1))
                .flatten(),
            is_equal: matches!(kind, '=' | 'b'),
        });
        Diff {
            left: "Left".to_owned(),
            right: "Right".to_owned(),
            rows: rows.collect(),
        }
    }

    /// Writes a digit for each visible row, and `[n]` for `n` hidden rows.
    fn write(rows: &str, opened: &[usize]) -> String {
        let diff = diff(rows);
        let opened = opened.iter().copied().collect();
        let places = Content::new(&diff).places(&diff, None, true, &opened);
        let write = |place: &Place| match place {
            Place::Row { row, .. } => format!("{row} "),
            Place::Fold(rows) => format!("[{}] ", rows.len()),
        };
        places.iter().map(write).collect::<String>()
    }

    #[test]
    fn a_change_contains_neighbors() {
        let content = Content::new(&diff("==~-+=b+="));
        assert_eq!(content.changes, [2..5, 7..8]);
        assert_eq!(content.change_at(4), Some(0));
        assert_eq!(content.change_at(5), None);
        assert_eq!(content.change_at(7), Some(1));
        assert_eq!((content.width, content.last_number), (6, 9));
    }

    #[test]
    fn three_equal_rows_stay_next_to_a_change() {
        assert_eq!(write("======~", &[]), "[3] 3 4 5 6 ");
        assert_eq!(write("~======", &[]), "0 1 2 3 [3] ");
        assert_eq!(write("~========~", &[]), "0 1 2 3 [2] 6 7 8 9 ");
        // One hidden row needs the same place as the row itself.
        assert_eq!(write("~=======~", &[]), "0 1 2 3 4 5 6 7 8 ");
        assert_eq!(write("~==~", &[]), "0 1 2 3 ");
        assert_eq!(write("=====", &[]), "[5] ");
        assert_eq!(write("", &[]), "");
        assert_eq!(write("======~", &[0]), "0 1 2 3 4 5 6 ");
    }

    #[test]
    fn a_long_row_has_several_places() {
        let diff = diff("=+");
        let content = Content::new(&diff);
        let places = content.places(&diff, Some(4), false, &HashSet::new());
        let place = |row, part| Place::Row { row, part };
        assert_eq!(places, [place(0, 0), place(0, 1), place(1, 0), place(1, 1)]);
        assert_eq!(place_of(&places, 1), 2);
        assert_eq!(
            content.places(&diff, Some(6), false, &HashSet::new()).len(),
            2
        );
    }
}
